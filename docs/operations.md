# Operations

How the public site runs: `https://soul.game` on the root-only production host, with immutable assets on
`https://cdn.soul.game`. Hosts, SSH users, keys and credentials live in deployment secrets and host settings, never
in the repository.

| Page | For |
|---|---|
| [release](release.md) | Shipping a commit: the release runs, handover, rollback |
| [the new engine's runbook](../v2/docs/runbook/README.md) | A world in trouble, its health, restarts, deploys, restores, alerts |
| [runbook](operations/runbook.md) | The launcher's day-to-day commands: health, logs, backups, world list and switches |
| [disaster recovery](operations/disaster-recovery.md) | A lost machine: where the restore pages are |
| [telemetry](operations/telemetry.md) | What watches the site: the look, the watcher, the restart record, the owners' health page |
| [CDN](operations/cdn.md) | `cdn.soul.game`: publishing, verification, the uploads Worker |
| [soul.game migration](operations/soul-game-migration.md) | Moving the CDN, links and the worlds' bucket off eden.art: order, checks, rollback |
| [auth](operations/auth.md) | Clerk sign-in and the shared account registry |
| [analytics](operations/analytics.md) | Cookieless visitor counts |

## What runs

Two systems run side by side on the production host, behind one Caddy front door:

- **The new engine** runs every world. Its programs run as the `souls` user in `souls.slice`: one `worldd@<world>`
  per world, one `souls-gateway@<world>` per world (the Soul gateway), and `souls-directory`, `souls-origin` (the
  viewers' stream), `souls-agents` (the agents' relay), `souls-alarms`, `souls-place`, `souls-mcp`, `souls-host`,
  `souls-watch-look`, the `souls-cost` timer, the `souls-usage` timer ([daily usage counts](operations/usage-counts.md))
  and the watch's two timers (`souls-watch-ask`, `souls-watch-hear`). Units are in `v2/tools/ops/units`; what the install put where is
  [install](../v2/docs/runbook/install.md), and what to do when a world is in trouble is
  [the new engine's runbook](../v2/docs/runbook/README.md). Worlds live under `/var/lib/souls/worlds`.
- **The launcher** (`tools/world-launcher`) serves the page (`apps/web`), the home page and its world list, sign-in,
  New world (made on the new engine through the directory, [runbook](operations/runbook.md#new-worlds-on-the-new-engine))
  and the platform feed. It binds each world's page to its new-engine world (`tools/world-launcher/v2-switch.mjs`,
  the binding in `/etc/souls/cutover-binding.json`). It runs as the systemd unit `sim-worlds@<stage>` (stage `production`), as the
  `simworlds` user: the keeper (`tools/world-launcher/keeper.mjs`) holds the port and runs the launcher from the
  release the link `/srv/sim-worlds/production` points at. Its settings are `/etc/sim-worlds/production.conf`
  (one line, `SIM_WORLDS_ARGS=...`) and its data `/srv/sim-worlds-data/production`.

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

## Health

What watches the site is in [telemetry](operations/telemetry.md): each machine's look (`GET /ops/watch`), the
watcher off the machine (`watch.yml`), each world's restart record and the owners' health page (`/ops/health`). A
world's own health: `bash v2/tools/ops/world-health.sh <world>` on the host
([a world restarting](../v2/docs/runbook/world-restarting.md#the-health-record)).

- `GET https://soul.game/__sim/healthz` is the launcher's: `{ok, service, build, auth, worlds, …, hostOk, hostCodes?}`.
  `hostOk` and short `hostCodes` are public; the numbers behind them are for loopback requests only.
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

## Backups

A new-engine world is kept by its log, shipped to the bucket as it is written, and restored from there
([log shipping](../v2/docs/runbook/log-shipping.md), [restore](../v2/docs/runbook/restore.md),
[restore the stores](../v2/docs/runbook/restore-stores.md)). What follows is the launcher stage's own backup.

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
then one restore drill from an hourly snapshot ([runbook](operations/runbook.md#hourly-run)).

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
environment), then restore the stage data folder from it (`restic restore latest --target <empty folder>`).

Restore drills from the off-site copy: 14 Nov 2026, first copy and drill (9 snapshots, 445 MiB stored; 13 of 13
databases passed `quick_check`; one world booted healthy with fake minds).
Run one again after any change to the backup settings.

## Logs

- A world: `journalctl -u worldd@<world>`; its gateway: `journalctl -u souls-gateway@<world>`; its restart record:
  the supervisor's `health/<world>.log` ([a world restarting](../v2/docs/runbook/world-restarting.md)).
- The launcher and keeper: `journalctl -u sim-worlds@<stage>`; handover state: `<data>/keeper.json`.
- Visitors' page errors: pages post to `/__sim/client-errors`; `node tools/world-launcher/op.mjs client-errors --port
  <port> --base /` summarises them.
- Operator actions on the launcher: `<data>/audit.jsonl` (`op.mjs audit`).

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
