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

  **How late a message can be:** GitHub starts scheduled runs late when it is busy, often by 5 to 15 minutes, so
  trouble that lasts is told within about 20 minutes, not two. A late message beats none. A small machine of our own
  can take the job over later with the same command (`--every 60` keeps it running).

  ```text
  node v2/tools/ops/watch/watch.mjs --instances v2/tools/ops/watch/instances.production.json --state state.json --sink github-issue --world-list https://soul.game/__sim/worlds.json
  ```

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
- trouble that lasts is told within two minutes (a run each minute, about 30 s a run), and so is its end;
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

Before it is relied on, the owner's checklist: where alerts go, and one test that a message reaches a person (stop a
test world's look server for two minutes and see the message arrive, then its recovery).

## Installing it on production

Run as the release owner, from the operator's machine, once the release carrying #5490 is on the production host
(`/srv/sim-worlds/production` holds `v2/tools/ops/watch/`). `PROD` and `WATCHER` are the ssh targets of the production
host and of a watcher's machine, when one is used instead of the workflow; set them in your shell first. Nothing
here restarts a world.

1. The look on production: a token, its files in `/usr/local/lib/souls/watch` (`install.sh watch`: the souls user
   cannot read the production checkout, so the unit runs this copy) and its unit (`v2/tools/ops/units/souls-watch-look.service`,
   as the `souls` user: it reads the worlds root, writes `watcher.json` there and reads the cgroup files), started now
   and at boot. Port 8091 must be free (`ss -ltn 'sport = :8091'`). From then on each release's move refreshes the
   files and the unit (`release.sh` `watch.tar`, on a machine with `/etc/souls/watch.env`), restarts the look once and
   wants `401` from it without the token, else puts the previous ones back and stops (`release.watch-unhealthy`).

   ```bash
   ssh "$PROD" 'set -e; umask 077; [ -s /etc/souls/watch.env ] || echo "WATCH_TOKEN=$(openssl rand -hex 24)" > /etc/souls/watch.env
   umask 022; P=/srv/sim-worlds/production/v2/tools/ops
   bash $P/install.sh watch /usr/local/lib/souls/watch
   install -m 644 $P/units/souls-watch-look.service /etc/systemd/system/souls-watch-look.service
   systemctl daemon-reload; systemctl enable --now souls-watch-look; sleep 2; . /etc/souls/watch.env
   ss -ltn "sport = :8091" | grep -q LISTEN && echo "look listening on 8091"'
   ```

2. The route, `/ops/watch` to that look, added to the live front door before its last `handle {` (the lines are
   taken from `v2/tools/ops/proxy/soul-game-moved.caddy`): once only, the file kept as `/etc/caddy/soul-game.caddy.before-watch`,
   and put back if Caddy refuses it.

   ```bash
   ssh "$PROD" 'F=/etc/caddy/sites/soul-game.caddy; set -e
   grep -q "handle /ops/watch" "$F" || { cp -a "$F" /etc/caddy/soul-game.caddy.before-watch
     node -e '\''const fs=require("fs"),[f,src]=process.argv.slice(1),s=fs.readFileSync(f,"utf8"),a="\n  handle {\n",b=fs.readFileSync(src,"utf8").match(/\n  handle \/ops\/watch \{\n[^}]*\}/);if(!b||s.split(a).length!==2)throw Error("expected one catch-all handle, and the watch block in "+src);fs.writeFileSync(f,s.replace(a,b[0]+a))'\'' "$F" /srv/sim-worlds/production/v2/tools/ops/proxy/soul-game-moved.caddy; }
   if caddy validate --config /etc/caddy/Caddyfile >/dev/null 2>&1; then systemctl reload caddy; else cp -a /etc/caddy/soul-game.caddy.before-watch "$F"; echo "refused: file put back"; exit 1; fi
   . /etc/souls/watch.env; curl -s -o /dev/null -w "soul.game/ops/watch %{http_code}" -H "Authorization: Bearer $WATCH_TOKEN" https://soul.game/ops/watch; echo
   curl -s -o /dev/null -w "without the token %{http_code}" https://soul.game/ops/watch; echo'
   ```

   Expected: `200`, then `401`.

3. The watcher. Its home is the scheduled workflow (above): it reads the token from step 1's file and posts to the
   issue, so nothing is to be added; send the test message. Only when a machine of our own takes the job over, on `$WATCHER`, each minute: a checkout of this repository, the look's token copied across without
   being printed, and the Discord channel's webhook in `~/.config/notify/webhooks/souls.url` (one line, mode 600,
   put there by the owner). The watcher asks over IPv4 first: the watcher's machine had no working IPv6 route on 29 Nov,
   and a look tried over it timed out (a false `unreachable`). Node 20 or later.

   ```bash
   ssh "$WATCHER" 'set -e; [ -d ~/.souls-watch ] || git clone -q --depth 1 https://github.com/soulsimulation/souls ~/.souls-watch; mkdir -p ~/.config/souls-watch; chmod 700 ~/.config/souls-watch
   cat > ~/.config/souls-watch/instances.json <<JSON
   {"instances": [{"name": "production", "url": "https://soul.game/ops/watch", "token_env": "WATCH_TOKEN"}]}
   JSON
   chmod 600 ~/.config/souls-watch/instances.json'
   ssh "$PROD" 'cat /etc/souls/watch.env' | ssh "$WATCHER" 'umask 077; cat > ~/.config/souls-watch/env'
   ssh "$WATCHER" 'cd ~/.souls-watch && set -a && . ~/.config/souls-watch/env && set +a && node --dns-result-order=ipv4first v2/tools/ops/watch/watch.mjs --instances ~/.config/souls-watch/instances.json --state ~/.config/souls-watch/dry-state.json --sink dry'
   ssh "$WATCHER" '(crontab -l 2>/dev/null | grep -v souls-watch; echo "17 * * * * cd \$HOME/.souls-watch && git pull -q --ff-only"; echo "* * * * * cd \$HOME/.souls-watch && set -a; . \$HOME/.config/souls-watch/env; set +a; DISCORD_WEBHOOK_FILE=\$HOME/.config/notify/webhooks/souls.url node --dns-result-order=ipv4first v2/tools/ops/watch/watch.mjs --instances \$HOME/.config/souls-watch/instances.json --state \$HOME/.config/souls-watch/state.json --sink discord-webhook >> \$HOME/.config/souls-watch/watch.log 2>&1") | crontab -'
   ```

   The dry run prints one line (`{"at":...,"looks":3,"down":0,"sent":0}` on a healthy machine) and no message.

4. One real message: a run with the memory threshold lowered below what the machine holds now, on its own state
   file, so it says `memory` and then, put back at 85 %, its recovery; both arrive in the channel.

   ```bash
   ssh "$WATCHER" 'cd ~/.souls-watch && set -a && . ~/.config/souls-watch/env && set +a && export DISCORD_WEBHOOK_FILE=~/.config/notify/webhooks/souls.url
   for pct in 10 85; do node --dns-result-order=ipv4first v2/tools/ops/watch/watch.mjs --instances ~/.config/souls-watch/instances.json --state ~/.config/souls-watch/drill-state.json --sink discord-webhook --memory-pct $pct; done; rm -f ~/.config/souls-watch/drill-state.json'
   ```

   Undo: `crontab -e` on `$WATCHER` (the souls-watch line); on production `systemctl disable --now souls-watch-look`
   and `cp -a /etc/caddy/soul-game.caddy.before-watch /etc/caddy/sites/soul-game.caddy && systemctl reload caddy`.

## Seeing the watcher itself

A watcher that dies is silent. Each look writes `$WORLDS_ROOT/watcher.json` (`at_unix_ms`), and the site owner's
health page (O21, `/ops/health`) shows it in each world's Watcher row: a time more than a couple of minutes old means
the watcher has stopped looking. The watcher's own last run is in its state file (`last.at`, what it saw, what it
sent).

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

## The proof run

`node v2/tools/ops/watch/drill.mjs --dir <empty folder>`, about 8 minutes on any machine: two test instances with
stand-in worlds, the watcher each minute with the file sink. It prints each message's delay from its event and the
silences, and exits non-zero when a message is missing, late (over 120 s) or extra. With `--memory`, about 4.5
minutes: one instance whose slice files and restart records are written as the kernel and the supervisor write them;
it passes on exactly four messages: `memory`, `killed` with the world's name, `restarting`, and the memory's recovery.
The fast checks are `node --test v2/tools/ops/watch/watch.test.mjs`.
