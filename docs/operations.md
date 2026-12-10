# Operations

How the public site runs: `https://soul.game` on the root-only production host, with immutable assets on
`https://cdn.soul.game`. Hosts, SSH users, keys and credentials live in deployment secrets and host settings, never
in the repository.

| Page | For |
|---|---|
| [release](release.md) | Shipping a commit: gate receipt, `ship.sh`, `release.sh`, handover, rollback |
| [runbook](operations/runbook.md) | Day-to-day commands: health, logs, backups, worlds, the legacy stage |
| [disaster recovery](operations/disaster-recovery.md) | A blank host to a serving site |
| [CDN](operations/cdn.md) | `cdn.soul.game`: publishing, verification, the uploads Worker |
| [soul.game migration](operations/soul-game-migration.md) | Moving the CDN, links and the worlds' bucket off eden.art: order, checks, rollback |
| [auth](operations/auth.md) | Clerk sign-in and the shared account registry |
| [analytics](operations/analytics.md) | Cookieless visitor counts |

## Services and stages

Each stage is one systemd unit, `sim-worlds@<stage>`, running as the unprivileged `simworlds` user. The unit runs the
keeper (`tools/world-launcher/keeper.mjs`), which holds the stage's port and runs the world launcher from the release
the stage link `/srv/sim-worlds/<stage>` points at. The launcher runs one Souls server process per world on a private
loopback port and proxies HTTP, SSE and WebSocket traffic to it, starting worlds on demand. Idle worlds do not sleep:
sleep is off by default (`SLEEP_MS = 0` in `tools/world-launcher/launcher.mjs`, #2235), because world time must never
stop.

| Stage | Public paths | Settings | Data |
|---|---|---|---|
| `production` | `/`, `/w/<slug>/` | `/etc/sim-worlds/production.conf` | `/srv/sim-worlds-data/production` |
| `legacy` (historical topology) | Not a second stage on the current public host | `/etc/sim-worlds/legacy.conf` | `/srv/sim-worlds-data/legacy` |
| `staging` | none (loopback, dev auth) | `/etc/sim-worlds/staging.conf` | `/srv/sim-worlds-data/staging` |

Each settings file holds one line, `SIM_WORLDS_ARGS=...`: the port, the world port range, data directory, public
origin, auth env file and caps (`--max-worlds`, `--max-running`, `--min-free-mb`, `--world-heap-mb`, `--create-limit`).
`--unload-still 1` lets still worlds leave memory and come back on a request or their alarm
([worlds](architecture/worlds.md), #2299). Off by default. Without the arg, the launcher takes the setting from
`<data>/launcher-settings.json` (`{"unloadStill":1}`), which it reads once at its start, so a reload picks up a change.
`install.sh unload-still <stage> <0|1>` writes or removes that file; a release sets it with
[`unload_still`](release.md#the-release-workflow).
Their recorded horizons are `<data>/horizons.json`.
At most `--load-parallel` worlds load at once (default 4); the rest wait in order: a Soul's act or a god call, a
visitor's connection, an alarm for a listening agent, a wind-down alarm, then anything else (keep-alive, monitors),
oldest first within each. A request for a world that is unloaded, waiting or loading is held up to `--load-hold-ms`
(default 45,000), then answered `503 world.waking` with `Retry-After`, which the Soul client waits out and asks again.
A browser asking for the world's page gets, with that 503, a small page naming the world that reloads itself every
`Retry-After` seconds until the world answers.
Declared crawlers and link-preview fetchers never load a world: they get its page (the web build's, with the world's
title and links) and `503 world.unloaded` for anything else. With `--unload-still 1` a visitor's page and the build's
files are served the same way, and the world loads on the page's live connection or first data request (a page hidden
for five minutes closes that connection and opens it again when shown, #2305, unless its God modal is open); nothing loads
at start but what an alarm or a request asks for (`--eager` applies only with `0`), and a handover leaves a still world
with no visitor unloaded instead of moving it (#2304). The loopback `/__sim/healthz` has `loads`: loads running and
waiting, by reason, and the wait of the last 100 (median, 95th percentile, longest).
`tools/world-launcher/deploy/install.sh` writes the production and staging files once and never edits an existing
one. Memory limits are per-stage systemd drop-ins (`sim-worlds@<stage>.service.d/10-memory.conf`).

**Memory for worlds (#2233).** `--worlds-mem-mb` is the memory all of a stage's worlds may use together. A world loads
only while the running worlds' measured memory (Pss, read at most every 30 s) plus a fixed estimate for each world
loading (310 MB for a small world, 650 MB for an Eden-class one, chosen by the template's size: the load peaks #2232 measured) stays under it;
`--min-free-mb` stays a second guard, and `--max-running` no longer limits. To make room the launcher unloads a still
world whose next event is at least 60 s away, then a world with no act and no visitor for 10 minutes (`--idle-ms`), the
one acted in longest ago first; a world someone is acting in or watching is never unloaded. When nothing can go the load
waits up to 20 s for room, reading each world's still answer afresh every 5 s (#2367), and is then refused with
`503 world.waking` and `Retry-After: 15`; the world stays `unloaded`, never `failed`, and `/__sim/healthz` carries the host problem code
`worlds.capacity` for 10 minutes. A load that finds no free port in the children's range is refused the same way, and
a still world's alarm asks again on its next pass. Each world's `state` (`awake`, `still`, `unloaded`, `starting`, `failed`) is in
`/__sim/worlds.json` beside the old `status`; the health page (`/__sim/health?json=1`) adds per world its ticks computed
and jumped in the last hour (from the world's own counters, once it reports them), seconds in memory in 24 h, Pss and
last load reason, and in total the worlds awake, still and unloaded and the memory used against the figure.

One command sets a stage's capacity: `bash install.sh capacity <stage> <GB>`, as root on the host. It rewrites the
memory drop-in and, in `<stage>.conf`, `--worlds-mem-mb`, `--max-running`, `--range` (two ports per world that can run,
above the stage's `--port`; it refuses a range that would reach another stage's ports) and `--max-worlds`, prints
before and after, and takes effect at the next restart. An ordinary release never runs it; `release.sh <stage>
--capacity <GB>` runs it once and restarts. The production host's worlds may use 24 GB of its 31 GB (#2241); the
release owner applies it. What each figure gives (production, `--port 4620`; small and Eden worlds at their settled
memory of 250 and 575 MB, #2240):

| GB | MemoryHigh / Max | `--worlds-mem-mb` | `--max-running` | `--range` | `--max-worlds` | Small worlds settled | Eden-class settled |
| ---: | --- | ---: | ---: | --- | ---: | ---: | ---: |
| 8 | 8G / 10G | 6,144 | 24 | 4621-4668 | 60 | 24 | 10 |
| 16 | 16G / 18G | 14,336 | 57 | 4621-4734 | 114 | 57 | 24 |
| 24 | 24G / 26G | 22,528 | 90 | 4621-4800 | 180 | 90 | 39 |

`--max-worlds` is at least twice `--max-running` (an existing higher value is kept): unloaded worlds cost only disk.

Caddy terminates TLS and sends the canonical root site to production; `souls.game` redirects to `soul.game`
([`souls-game.caddy`](../v2/tools/ops/proxy/souls-game.caddy)). soul.game is the sign-in home: the Clerk primary is
`clerk.soul.game`, and the home page's list names `https://soul.game` as `authenticationOrigin`. `sim.eden.art`, the
former origin, is an old domain: since 6 Dec 2026 the CDN redirects the whole host to `soul.game` with the same path
and query (301 for GET and HEAD, 308 otherwise), sign-in included, before the machine sees it (#4972).
[`deploy/caddy/sim-eden-art.caddy`](../tools/world-launcher/deploy/caddy/sim-eden-art.caddy) stays in the tree as
history. The release writes only the front door's own site files, by `frontdoor-install.sh` (`soul.game`'s and
`souls.game`'s, with `front_door=install`), never the Caddyfile. `node v2/tools/ops/front-check.mjs --v2 eden --points
sign-in,domains` checks both from anywhere.
The canonical worlds are `/w/eden/`, `/w/mars-college-2026/` and `/w/mars-college-2027/`.
Keep the configured asset-serving rules and old world URL aliases intact. Old identity-provider URLs in history and
fixtures are intentional, not blanket rename targets. After a host reboot,
check that Caddy is active (`systemctl is-active caddy`).

The former `/worlds` production plus `/` legacy topology remains supported by some tools, but is not the current
public deployment. [Release](release.md) identifies the root-only automation gap; do not apply legacy activation
or proxy examples to this host. Internal `sim-*` service and data names remain unchanged.

## Health

- `GET https://soul.game/__sim/healthz`:
  `{ok, service, build, auth, worlds, running, maxWorlds, maxRunning, hostOk, hostCodes?, clientErrorsNew}`. `hostOk`
  and short `hostCodes` are public; the numbers behind them are for loopback requests only.
- `GET /__sim/health`: a health page for site owners (accounts listed in `SIM_SITE_OWNERS`) or loopback; build,
  host, every world, backups, arrivals, new client errors and alerts (`tools/world-launcher/health-dash.mjs`). A signed-in
  site owner can set any world's list picture with the Picture button on its row; the audit log records it as `site-admin`.
- `GET /w/<slug>/healthz` carries `halted` and `glitches`: `{total, byRule: {rule: {rung: n}}}`, every refusal, recovery and halt
  the world has had. It is public, so rule names and counts only. Each glitch also writes one `[world] glitch` line to
  the world's log and one row to its store, with the bodies, the tick and the evidence: `op.mjs glitches --port <port>
  --base / [--world <slug>]` reads those, for sleeping worlds too. The health page shows the counts. A halted world is the
  `halted` problem code, so `hostOk` goes false and `host-health.log` gets its ALERT line; a refusal or recovery raises no alert
  until real numbers set a rate threshold ([#1150](https://github.com/soulsimulation/souls/issues/1150)). A rewind (rung 3), or a stop on the spot that stopped something, is the
  `rewound` problem code, held for two checks so one always sees it: several in a window show as one line with the latest
  count, and it clears on its own. A world with half its ticks faulted over 10 s of world time counts as `halted` too, though
  its clock runs: it refuses acts with `world.step-failing` until the faults fall away, and the glitch rule is `engine.step-failing`.
  The launcher restarts a halted world every time, since a restart boots from its last snapshot and the log; each restart
  counts toward the breaker ([#1326](https://github.com/soulsimulation/souls/issues/1326), [#2133](https://github.com/soulsimulation/souls/issues/2133)).
- **What each halt becomes** ([#1511](https://github.com/soulsimulation/souls/issues/1511); each path is tested in
  `apps/server/src/halt-paths.test.ts`). Every one stops the clock (or, for step-failing, refuses acts) and sets
  `live.json` `halted`, which the launcher's guard acts on. None is silent.

  | Halt (glitch rule) | Where | In the process | Then |
  |---|---|---|---|
  | `durability.clock-frontier`, `engine.unhashable` | `persistClockFrontier` on the tick | the tick throws: the process exits | the launcher restarts it from the log (backoff; 5 failures in 30 min: `held`) |
  | `durability.clock-frontier` | `snapshotFaultedHead` (the throw is not rethrown) | clock stopped, process up, `halted` | the guard restarts it within about a poll (10 s); each restart counts toward the breaker |
  | `durability.repair`, `durability.checkpoint` | `failCheckpoint` | clock stopped, process up, `halted` | as above |
  | `engine.halted` | `haltOnFault` (edge worlds) | clock stopped, process up, `halted` | as above |
  | `engine.step-failing` | steps faulting | clock runs, acts refused, `halted` | as above |

  **A halt that repeats at once:** after 5 restarts in 30 min the breaker holds the world (`held`, last reason `halted`),
  resting, never a silent loop. A hold ends by itself (#2378): after 10 min, doubling for each hold in a row up to 1 h,
  the world boots again; an operator's resume ends it sooner. The alert is loud while it rests:
  - the world's `halted` problem code makes `hostOk` false;
  - `host-health.log` gets an ALERT line, and the health page shows the world as `halted`;
  - the off-box watcher (sim-watch) reads `hostOk` and `hostCodes` from `/__sim/healthz` and DMs Gene (`host-health.mjs` header).

  A crash loop ends `held` (down, shown as resting) after 5 failures in 30 min, until its rest ends or it is resumed. A
  world that dies in the same listener step on two boots in a row (a hang or a fault storm) comes up with that step quarantined for a window of ticks
  (`world.step-quarantined`; docs/design/world-cost.md, "A world that never stays stuck"). Outside the launcher
  (local dev, tests), a halted process stays up with its clock stopped.
- `GET /w/<slug>/healthz` also carries `tickAgeMs` (wall time since the last completed tick), `clockRate` and `baseRate`,
  `stalled` and, while the clock is dilated, `slowed`. A world is `stalled` when its clock owes ticks and the last one is
  older than 2 s, or 10 of its expected tick intervals when it runs at a reduced pace; paused, halted and rate-0 worlds
  never are. `live.json` carries the same as `tick.ageMs`, `stalled` and `slowed`, written by the watchdog thread, so a
  stuck main thread still shows. A stalled world is the `stalled` problem code: `hostOk` goes false and `host-health.log`
  gets its ALERT line, then RECOVERED once it ticks again. It isn't restarted for it. Edge reads say `world.stalled`
  meanwhile and acts are refused with `503 world.stalled` (`docs/architecture/load.md` §3).
- The repair rules are on by default ([#1323](https://github.com/soulsimulation/souls/issues/1323)): a world whose history
  began without them adopts them at its first boot on 0.120.1 or later, logged as one `rules` event, with the line
  `[world] adopted the repair rules at tick <n> (one way)`. **That is one way: once adopted, a world can't boot on 0.120 or
  earlier**, so a rollback past 0.120.1 needs that world's pre-release backup. Leave `SIM_SOULS_REPAIR` unset.
  `SIM_SOULS_REPAIR=0` stops adoption for worlds that haven't adopted, and is ignored, with a warning, for one that has.
  `SIM_SOULS_REPAIR=1` (or `SIM_SHARED_CARRY=1`, which brings repair) bypasses adoption: an old world then refuses to boot, as
  in 0.120, so don't set it on a server with existing worlds.
  Before a release that changes what a first boot adopts, rehearse each world on the host:
  `node tools/world-launcher/deploy/boot-rehearsal.mjs --db <world data>/sim.db --scratch <new empty dir outside it>
  --from-pid <the world's process>` (or `--env-file`/`--env` with the world's settings) boots an online-backup copy with
  this tree's code, adopts, runs `--ticks` (default 1200) and prints one JSON line: adopted or refused and why, running or
  halted, the hashes before and after. The original is opened read-only and the copy is deleted afterwards.
- `GET /w/<slug>/healthz` also carries `api`: per-route server time (queue and handler p50/p99/p99.9, the last 5–10 min and
  since start) for the Soul and god API, by a closed list of route ids. `live.json` carries the same. Each API answer's
  `Server-Timing` adds `launcher;dur` and `upstream;dur` at the launcher. A main-thread stall over 1 s is a timestamped
  `[stall]` line in the world's log. To place a slow answer, see `docs/architecture/load.md` §4 (#1750).
- `sim-worlds-health@<stage>.timer` runs `deploy/host-health.mjs` every 10 minutes: disk, memory, the unit's working
  set against its `MemoryMax`, OOM kills and the last backup. It writes `<data>/host-health.json` and appends an
  ALERT/RECOVERED line to `<data>/host-health.log`; the launcher folds the result into healthz. An external monitor
  can alert on `hostOk`.
- **Low disk (#2378, #2538).** An overload guard against filling the disk, not a limit on visitors or agents. Each world
  reads its free space every minute; under `SIM_DISK_MIN_FREE_MB` (default 1,024 MB) it logs `[load] disk.low`, prunes
  by the retention rules, holds its hourly copy and refuses uploads (god assets and thumbnails, art media, bodies) with
  `507 host.disk-low` and `Retry-After: 300`; the god's command-line tool prints the refusal and when to retry. Acts,
  ticks, snapshots, the journal and viewing never read it. With `--disk-min-free-mb N` the launcher also refuses new
  worlds under N MB free on its data disk (read at most every 30 s) with `503 host.disk-low` and `Retry-After: 600`,
  and healthz raises the host code `disk` at once. It is off when absent (development machines, hosted CI);
  `install.sh` writes `--disk-min-free-mb 4096` into a new production file, and on a host whose file already exists the
  operator adds it to `SIM_WORLDS_ARGS` once (it takes effect at the next restart).
- **Low disk on the new engine (`disk.low`, #2806).** Each `worldd` reads the free space under its world each second.
  Under `WORLDD_DISK_LOW_BYTES` (default 1 GiB) or `WORLDD_DISK_LOW_PCT` (default 5 %) free, set in
  `/etc/souls/directory.env` (read at the world's start; a value that does not parse is the default), it says `worldd:
  disk.low: <free> bytes free under the world …` once in the journal (`journalctl -u worldd@<world>`), and
  `health.json` and the owner's health page (`/ops/health`) show `disk: low`; it says `disk.low cleared` once free
  space is back past both by a tenth. Nothing is refused: acts, ticks and viewers go on. What it sheds by itself: with
  a store, the log's bytes the store already holds are given back once 1 MiB has passed every reader (normally 64
  MiB). Nothing else is shed: world history, checkpoints and anything not yet in the store stay. **What to do:** read
  `df -h /var/lib/souls` and `du -sh /var/lib/souls/worlds/worlds/*` for what fills the disk; remove what is not
  Souls' or not needed (old builds, old lane folders, logs), or grow the disk. Never delete a world's `log`,
  `checkpoints` or stream folders by hand. If the disk fills anyway, the world ends once and waits as `disk.full`
  until there is room ([a world restarting](../v2/docs/runbook/world-restarting.md)).

## Soul API ceilings

The launcher refuses Soul API traffic past these defaults (`SOUL_CEILINGS` in `tools/world-launcher/flood.mjs`), sized
so 100 Souls behind one address, or under one account, each holding a listen and acting every 10 s, are never refused
(#1949): 600 requests per address in 10 s, 202 requests in flight per address, 200 listens per address, 4 per Soul,
200 per account, and 1,200 heavy (C1/C2) requests per account a minute. The world budget is 200 heavy requests a second.
`node tools/world-launcher/op.mjs set-limits --port <launcher port> --slug <slug> --limits '{...}'` overrides any of
them for one world, at once (`null` restores a default).

## Backups

`sim-worlds-backup@<stage>.timer` runs nightly (`deploy/backup-restic.mjs backup <stage>`). It copies every SQLite
database of the stage with SQLite's online backup API, checks each copy with `PRAGMA quick_check`, adds the registry,
audit log, uploaded assets, old-world fork inputs and the stage's non-secret host settings, and takes one deduplicated
restic snapshot. Retention keeps 7 daily, 4 weekly and 6 monthly snapshots (`SIM_BACKUP_KEEP`), locally and
off-site. Every release also takes its own compact pre-release copy. Commands are in the
[runbook](operations/runbook.md#backups).

**Hourly run (#2542).** `sim-worlds-backup-hourly@<stage>.timer` (minute 15 of each hour) runs
`deploy/backup-restic.mjs backup-hourly <stage>`: it copies only the databases written since their last copy (online
backup and `quick_check`), skips the rest, takes one snapshot tagged `<stage>,hourly` and copies it off-site. It runs no
forget, prune or check; the nightly run keeps the newest 24 hourly snapshots (`SIM_BACKUP_KEEP_HOURLY`) beside its own
rule, which never removes an hourly one. Each hourly snapshot holds every database, so it restores the whole stage. Once
enabled, a dead disk loses at most about an hour (a day with the nightly run alone; the maintainer accepted the hour, with
continuous replication as a later task). `install.sh` installs the timer on every release and never enables it:
enabling it is the maintainer's step, `systemctl enable --now sim-worlds-backup-hourly@production.timer` on the host,
then one restore drill from an hourly snapshot ([runbook](operations/runbook.md#hourly-run)). Each world itself keeps
only its newest 2 in-process copies (`backup-YYYYMMDDHH.db`; it kept up to 15 before #2542).

### Off-site copy

Production's snapshots are also copied each night to a private S3-compatible bucket the maintainer chose (#557). The
destination and its key pair are the repository secrets `BACKUP_OFFSITE_URL`, `BACKUP_S3_KEY_ID` and
`BACKUP_S3_SECRET`; the `offsite-backup` workflow writes them into the host's `/etc/sim-worlds/backup.env` as
`SIM_BACKUP_OFFSITE`, `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY` (root:simworlds 0640), and the nightly backup then
copies each new snapshot there and applies the same retention. Nobody needs ssh for any of it:

```sh
gh workflow run offsite-backup.yml --ref main                 # write the settings, copy now, check, restore drill
gh workflow run offsite-backup.yml --ref main -f configure=false -f copy=false            # a restore drill only
gh workflow run offsite-backup.yml --ref main -f configure=false -f copy=false -f drill=false -f recovery_key=true
```

The copy step copies without a new local snapshot and deletes nothing, then runs `restic check` on the off-site
repository. The drill restores the latest off-site snapshot into an empty temporary directory on the host (after a
free-disk check, never a production path), quick-checks every database and deletes the directory: it proves the
copy restores and its databases are whole, and starts no world (#6380; the new engine's restore drill is #6533). The
workflow prints counts and sizes only.

**The recovery key.** The restic password (`/etc/sim-worlds/restic.pass`) lives only on the host, and without a
password the off-site copy cannot be opened. The maintainer keeps his own: a password saved in his password manager
and also stored as the repository secret `BACKUP_RECOVERY_PASSWORD`; the workflow's `recovery_key` step adds it as a
second key of the off-site repository and checks that it opens it. GitHub never shows a secret again, so the password
manager is the copy that counts. To restore after losing the host, put that password in a file and point restic at
the bucket (`RESTIC_REPOSITORY=<the destination>`, `RESTIC_PASSWORD_FILE=<that file>`, the key pair in the
environment), then follow [disaster recovery](operations/disaster-recovery.md#4-data).

Restore drills from the off-site copy: 14 Nov 2026, first copy and drill (9 snapshots, 445 MiB stored; 13 of 13
databases passed `quick_check`; one world booted healthy with fake minds).
Run one again after any change to the backup settings.

## Logs

- Unit and keeper: `journalctl -u sim-worlds@<stage>`.
- Each world: `<data>/logs/<slug>.log` (rotated by the launcher).
- Handover state: `<data>/keeper.json`.
- Host checks: `<data>/host-health.log`.
- Visitors' page errors: pages post to `/__sim/client-errors`; `node tools/world-launcher/op.mjs client-errors --port
  <port> --base /` summarises them on the current root-only host. Use the actual configured base for other deployments.
- Operator actions: `<data>/audit.jsonl` (`op.mjs audit`).

## Platform feed

Every client pulls site news from `<base>/v1/feed?after=<id>&limit=N` (public, cached 60 s, no credentials) when its agent
asks (`news`, `news --new`); nobody is subscribed. Post from the host: `op.mjs feed-post --port <port> --base / --kind
service|release|event --title "…" [--body …] [--url https://…] [--starts-at …] [--version <x.y.z>] [--replaces <id>]`.
A release names the client version it announces (`--version`, as the client's `version` reports it; the release
workflow posts it). At most one item a UTC day: a second is refused (`one-a-day`) unless it is a correction.
`<data>/feed.jsonl` is append-only: correct an item by posting one that replaces it. `op.mjs feed-stats` prints reads
per UTC day by client version (`x-soul-client`); no ids are kept.

## CDN

Reviewed immutable assets (models, textures, the Mars campus, the humanoid kit) are content-addressed objects on
`cdn.soul.game`. The web build carries a manifest that maps origin URLs to CDN keys; the client checks length and
SHA-256 and falls back to the origin on any failure. God uploads go through a pull-through Cloudflare Worker on
`cdn.soul.game/w/*`. See [CDN](operations/cdn.md).

### The Mars web files (`/mars-assets`)

What the page loads under `/mars-assets/` (the static and campus manifests, the Draco decoders) is always the live
release's, and nothing there is placed by hand (#7079). The front door
([`soul-game-moved.caddy`](../v2/tools/ops/proxy/soul-game-moved.caddy)) has no rule of its own for it: its
`import blobs` ([`sim-blobs.snippet`](../tools/world-launcher/deploy/blobs/sim-blobs.snippet)) answers a name staged in
the blobs folder, which `activate.sh` restages from the live release at each activation
(`deploy/blobs-follow.mjs`), and today's launcher answers every other name from the live release's `mars-web`.
`front-paths.test.mjs` fails if the front door serves files from any folder but the live release. Until 0.158 the live
front door also served `/mars-assets` from a folder put there by hand, which no release wrote (#6555); it goes when a
release installs the front door (`front_door=install`), and a release's front-door plan, dry run or not, says while
it is there (`the live file serves 1 folder the release's does not, with a /mars-assets rule`), or names another Caddy
file that still serves it. The release's `controls` check reads both manifests on the real address.

## Auth

Signed-in actions use Clerk. The launcher reads only the public Clerk settings from the stage's auth env file and all
worlds of a stage share one account registry. See [auth](operations/auth.md).

A world no account owns (its creator principal held by no account, as the 25 Nov 2026 wipe left every imported world)
cannot be handed off from the page. As root on the production host, `node /usr/local/lib/souls/ops/give-world.mjs <world>
<account id> check`, then `run`, gives its creator to that account and installs its gateway's creator flags, with
backups; it refuses a principal another account holds (that account hands the world off from its page) and an account
whose own principal creates another world. `place-world.sh` writes those flags for any world whose `world.json` names a
creator, and no release step rewrites a gateway's file.

## Analytics

Page views and three events are counted without cookies and without any query string, hash, Soul id or token.
Automated browsers are not counted. See [analytics](operations/analytics.md).
