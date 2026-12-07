# Releasing Soul, until 0.157

The text of `docs/release.md` as it stood at 0.157, kept unedited (only its relative links are rebased to this
folder). The path a release takes now is [release](../release.md); where the two disagree, that page and the
workflows win. Sections here describe the old server's release (`ship.sh`, `release.sh`, the handover, the gate
receipt, the freeze) in more detail than the current page carries.


How the version lines relate and what a release carries: [versioning](../process/versioning.md). Engine v2 releases
(`release-v2.yml`, `rollback-v2.yml`) and the checks a v2 release head must pass: [v2/docs/release.md](../../v2/docs/release.md).

## Release owner

The development coordinator is the release owner (maintainer decision, 2026-11-06). It runs each release end to end:
the gate receipt for the exact head, `ship.sh` with its backups, the post-ship checks (healthz, walks, cdn-walk),
rollback on failure, the changelog and the GitHub Release. Production deletes still need the maintainer's explicit
yes. If a permission classifier refuses a step, the coordinator reports the exact step, the workaround it tried and
the exact command for the maintainer to run; it never hands back silently. One owner holds an active release head;
lanes and the repo steward don't deploy or run paid gates.

## Current production topology

The canonical site is `https://soul.game`, with production built and launched at base `/`; `souls.game` redirects
to it. Internal service/data names stay `sim-*`. There is no second public legacy stage on this host.
A release is [`ship.sh`](#shipsh) run on the exact commit, normally through [the release workflow](#the-release-workflow)
(`release.yml`), which the release owner dispatches itself with no ssh: a `receipts_only` run, then the ship with
`dry_run=false`, with the browser checks on a `souls-timed` GPU runner ([the eyes](#the-eyes)). ship.sh sets `SIM_WORLDS_BASE=/`, so the sealed build
and launcher base match. Do not start a new gate to compensate for a missing receipt without authorization.

## Historical dual-stage deployment

This section and [`ship-dual-stage.sh`](#ship-dual-stagesh-historical) describe the old host. Current production does not use them.

A release puts one exact commit on its target host. The historical deployment uses two launcher **stages**, each a
`sim-worlds@<stage>` systemd unit running the world launcher under its keeper (`tools/world-launcher/keeper.mjs`):

| Stage | Serves | Build id | Release directory on the host |
|---|---|---|---|
| `production` | `https://sim.eden.art/worlds/` (every world people create) | `we-<sha12>` | `/srv/sim-worlds/releases/we-<sha12>` |
| `legacy` | `https://sim.eden.art/` and `/w/<key>` (the original worlds) | `we-<sha12>-root` | `/srv/sim-old/releases/we-<sha12>-root` |

Both stages ship from the same commit in the same release. A `staging` stage (loopback only, dev auth) also exists
in `release.sh`; ship.sh does not use it. See [operations](../operations.md) for the services themselves and
[the runbook](../operations/runbook.md) for day-to-day commands.

## When to release

Only for a significant upgrade, or for a critical fix: a core path broken on the live site (a world won't draw,
sign-in fails, a new person can't get a Soul at all, data is lost or corrupted). Everything else (first-day polish,
timing, wording, tests) merges to main and waits for the next real release, about once a day, in the morning EST.
Prove a fix on the real address or a production-like setup before releasing it.

A release costs about two hours: about 50 minutes of build and deploy, about 20 minutes of checks on soul.game, and a
first-day walk of at most 15 minutes that uses real usage (three paths, step 7 and step 8; the explore phase only when
asked). So never release just because a lane finished, and release at most once
a night unless a core path is broken, saying why in the morning report. The reasons:
[release cadence](../process/development-coordinator.md#release-cadence).

## Release order

0. **Client stamp.** The client is stamped on main, before a release head is picked (0.133 R13): after each push that
   changes the client, `eden-sync.yml` rebuilds `eden.mjs` and, when `eden.mjs` or `skill.md` changed since the last
   release (the newest `v*` tag) and the client is not stamped, stamps it (`release-client.mjs stamp`: `stamp.mjs`
   with the next patch) in its own pull request (`bot/eden-sync-<sha12>`, `merge:ready`). The release only checks the
   head (`release-client.mjs check`) and refuses one from before that pull request merged, naming it; it never makes a
   commit of its own that would need CI again ([versioning](../process/versioning.md#the-client-version)).
1. **Gate receipt.** The candidate commit has a clean full-scope receipt from the
   [remote gate](../testing/remote-gate.md) (`tools/test-harness/release-gate.sh`), combined with the V7 browser walk
   into a ship receipt (`tools/test-harness/ship-receipt.mjs`). Start the gate after the head's push-to-main CI run is
   green: the gate takes V1, V2-build-root, V3-client-cli, V3-launcher-unit, V4-web and V5 from that run and runs only
   V2-build-worlds, V3-harness, V3-walk, V3-bundle, V3-packages, V3-mars-engine and the V6 scenarios on Modal, about 30
   minutes, while V7 runs locally ([CI evidence](../testing/remote-gate.md#ci-evidence)). Without a green CI run at the
   head it runs the whole contract on Modal. Clean means no new failures, no blockers and no
   unexpected skips. A scoped candidate gate (`--scope auto`) is useful during development but never makes a ship
   receipt.
2. **Build exactly HEAD of a clean tree.** `release.sh` refuses uncommitted tracked changes and ships `git archive
   HEAD`, so the build id names exactly what runs.
3. **CDN first.** Any new immutable asset the web build's CDN manifest references is uploaded to `cdn.soul.game`
   and verified before the release ([CDN](../operations/cdn.md)). The client falls back to the origin on a CDN miss,
   but a release must not depend on that.
4. **Staged ship.** `tools/world-launcher/deploy/ship.sh` takes a read-only snapshot, stages without activating, boots a
   copy of every world's database with the staged tree (the rehearsal), makes row-verified backups, starts the live
   probe and does one guarded reload, in that order (below).
5. **healthz.** Each activation checks the stage's `/__sim/healthz` reports the new build and every registered world
   answers; afterwards `https://soul.game/__sim/healthz` shows `build`, `worlds`/`running` and `hostOk`.
6. **Walks.** Real-Chrome arrivals on desktop and phone, the poster and stall checks. ship.sh's healthz step also asks
   `<origin>/pair?code=TEST` and fails the run unless it is the pairing card (200 with its module; a 403 is Caddy unable
   to traverse `/srv/sim-worlds`, which install.sh's `caddy_traverse` grants on every install).
6a. **First day.** Before the release, the first-day journey runs on the local prod-like stack
   ([`tools/release/first-day/steps.mjs`](../../tools/release/first-day/steps.mjs), two recorded takes: the approval card on
   the open world page, arriving, your Souls, follow; then a `#soul/<id>` link and a reload); after the deploy, the
   `first-day` skill on soul.game with a naive agent. Any failed step stops the release.
7. **cdn-walk.** `tools/cdn/cdn-walk.mjs` proves the live pages load mapped assets from the CDN.
7a. **First-load mirror.** `tools/cdn/mirror-first-load.mjs https://soul.game/w/eden/ --apply` copies the release's own
   script and style files and the replica from the live origin to the CDN; the launcher names the copies to new pages
   within a minute ([first load](../operations/cdn.md#a-new-viewers-first-load)). Until it has run, pages load them from
   the host as before, so a release never waits on it.
8. **Feed.** Once the activation and healthz pass, a real ship posts one `release` item to the site feed through the operator
   route on the host (`/__sim/op/feed-post`, loopback only): the client version, the changelog link
   (`<origin>/changelog#v<version>`) and `minClient` when `SOUL_CLIENT_MIN` was raised since the last release. The link
   is the release's id: a retry that finds it in the feed posts nothing. It posts before the browser checks' verdict
   and whatever that verdict is; a failed verdict still fails the run and prints the rollback command.
9. **Explore's place pictures.** Nothing to do: a minute after it starts, the launcher draws each moved world's places
   that have no kept picture in the background (one run at a time, its own headless browser at the lowest CPU priority;
   [cutover](../../v2/docs/cutover.md)); kept pictures survive releases. `/__sim/launcher`'s `placeShots` shows the run and
   what is still missing. A run needs the release's Playwright Chromium in the launcher's `PLAYWRIGHT_BROWSERS_PATH`
   (`browserType.launch: Executable doesn't exist` in `<data>/place-shots/<slug>/draw.log` means it is not installed).
   If the host cannot draw them (its log says `still missing`), draw them on another machine:
   `tools/world-launcher/deploy/place-shots.sh --dry-run`, then `tools/world-launcher/deploy/place-shots.sh`.
10. **Rollback on failure.** A failed handover or health check rolls back on its own; any later failure stops the run
   and prints the exact rollback commands. Code is rolled back; data never is.

## Post-checks

After the workflow ships, the release owner looks at the real address in Playwright's Chromium with the signed-in
test profile ([`tools/release/post-check.mjs`](../../tools/release/post-check.mjs); look at every screenshot), then walks
the first day there (`node tools/first-day/first-day.mjs --site https://soul.game --profile <profile>`). A check
leaves no world running that was not running before the release: every world holds about 1.9 GB from its start, even
empty, and on 28 Nov the five a post-check or a first-day run had made and only unlisted (walk-0148 to walk-0151,
fd-god-a) were 9.5 GB of the 19.9 GB the worlds held, until the memory limit ended a world every 35 s (#5492).

0. **Before the release**, the worlds running on the machine, as root there and with this checkout's copy piped in:
   `ssh <the machine> 'node - list' < tools/release/running-worlds.mjs > .local/release-<v>/worlds-before.json`.
1. **Eden:** `node tools/release/post-check.mjs eden .local/release-<v>/post`: the home page, Eden draws, God Mode
   for the signed-in profile, stream requests 200.
2. **New world, God Mode for its maker:** `node tools/release/post-check.mjs newworld .local/release-<v>/post
   walk-<v>`: made from the home page's New world (Eden village), it draws, its maker sees God Mode; then the check
   **archives the world it made**, also when a step failed, and passes only when the directory says `archived` and the
   world is off the account's list. The archive is the creator's own (`POST /v1/worlds/archive`, as God Mode's Forsake
   world sends it), carried out by the placement oneshot [`v2/tools/ops/archive-world.mjs`](../../v2/tools/ops/archive-world.mjs):
   both units stopped, all data kept, restorable by an operator ([world archive](../../v2/docs/runbook/world-archive.md)).
   Why archive and not one standing `release-walk` world: the step proves what a person does, making a world, from
   the button to its first frame and its maker's God Mode; a reset of a standing world would prove a different path,
   and that world would hold its 1.9 GB between releases. A leftover from an earlier check is archived with
   `post-check.mjs archive <out> <name>`.
3. **First day:** a `--site` run archives every world its account made during the run (the account's worlds before
   and after, each new one archived through the same route), also when it stops half way or is interrupted; a world
   it could not archive fails the run (`aborted`) and is named in `report.json`'s `archived`.
4. **Last, the worlds running again:** the same command into `.local/release-<v>/worlds-after.json`, then `node tools/release/running-worlds.mjs compare .local/release-<v>/worlds-before.json
   .local/release-<v>/worlds-after.json`. It fails with `release.extra-world: <name> (<instance>)` for each world
   running now that was not before; archive it (step 2's `archive`) and compare again. A world fewer (one the release
   skipped, disabled) is not a failure.

## Shipping a pinned sha

`release.yml -f sha=<full sha>` ships that exact commit while main keeps merging, so no freeze is needed. Preflight
(`tools/world-launcher/deploy/ship/release-pin.mjs check`) refuses a sha that is not the full 40-hex commit, not an
ancestor of `origin/main`, or not newer than the last release tag on main (`v0.*`, so nothing ships backwards), then
checks it out: the changelog check, the client check, the receipts, ship, eyes and publish all use it, never main's
HEAD. `RELEASE_FREEZE` is not consulted. The run's title names the sha (`release <version> at <sha>`), which is how
[eyes](#the-eyes) matches a run at main's head to the commit it ships. Gate the sha, then dry-run and ship it:

```sh
gh workflow run gate.yml -f sha=<sha>                                                  # baseline: the last release before it
gh workflow run release.yml --ref main -f version=0.131 -f sha=<sha>                   # dry run
gh workflow run release.yml --ref main -f version=0.131 -f sha=<sha> -f dry_run=false  # the release
```

Publish tags the sha and opens the changelog pull request against main with the fragments as of the sha that are still
on main; fragments merged after it wait for the next release. The sha must contain this change (the eyes it runs come
from its own tree, so preflight refuses a sha without `release-pin.mjs`). The workflow comes from main while ship.sh,
eyes and the receipt checks come from the sha's tree, so pin a recent commit. A pin whose client is not stamped yet is
refused at preflight: pin the merge of eden-sync's pull request or a later commit. Without `sha`, a release ships
main's HEAD under the freeze below, as before.

### A patch release in one run

One dispatch takes a merged sha through both releases at that sha (0.133 R13): today's system (ship, eyes, publish)
and Engine v2's ([release-v2.yml](../../v2/docs/release.md), called twice). Preflight runs Engine v2's checks too, so a
refusal on either side stops both before anything moves. The **v2** job builds and stages by hash, under ship's own
conditions; **v2-move** runs as soon as it has staged and moves every world by canary (a world whose `worldd@` unit is disabled was stopped on purpose and stays stopped: not deployed, not counted), then the gateway, the directory and the viewers' origin; **ship** and **eyes** start only once it
has passed; **eden-check** reads `/w/eden/` (HTTP 200 and the build it should name); publish waits for all of it and
makes the tag, the GitHub Release and the changelog pull request once. Engine v2's checks count the merge queue's green `ci` run at the sha, so a
merged fix needs no CI run of its own on main: the v2 legs' tests ran on the pull request's own head, not on the tree
that ships, which the queue only compiled. When the build cannot read Eden's store, `-f reseed=fresh` runs Eden's
reseed on the machine before the move, with Eden as the canary (a dry run runs its pre-check only); its label and undo
(`rollback-v2.yml -f reseed=<label>`) are in the summary even when it stops.

**The order, origin first (#5829).** preflight, then v2 (stage), then **v2-move**, then ship and eyes (activation,
probe, walks, poster, stall), then eden-check and controls, then publish. The page is activated and walked only once
the origin, gateway, directory and worlds it reads have moved to the same build. A page that needs something only the
new origin serves (0.153's joined-object read of a world's parts and words, #5722, answered 404 by the old origin)
therefore walks clean with no manual step. The rule that Eden's page never moves under the checks still holds: the
whole move ends before the eyes job starts and the probe begins to watch, and nothing in the run moves anything after
that. The cost is the usual server-first one. Until the activation, the live page reads the new origin, so the origin
keeps answering what the page before it reads. If ship then stops or its checks fail, Engine v2 stays moved:
`rollback-v2.yml` takes it back, and the summary says so. A dry run moves nothing (v2-move runs the reseed's
pre-check and the plans only), and its eyes walk the live page. A dry run therefore never sees the new page against
the new origin; `tools/world-launcher/release-order.test.mjs` checks the order instead.

```sh
gh workflow run release.yml --ref main -f version=0.133.1 -f sha=<merged fix>                    # dry run, both
gh workflow run release.yml --ref main -f version=0.133.1 -f sha=<merged fix> -f dry_run=false   # the release
gh workflow run release.yml --ref main -f version=0.133.1 -f sha=<merged fix> -f dry_run=false -f reseed=fresh
```

## Release freeze

Without `sha`, `release.yml` ships main's HEAD, and its receipt must be for exactly that commit, so nothing may merge
between the pin and the real ship's dispatch (#1838). The freeze is the repository variable `RELEASE_FREEZE`, holding the pinned sha
(optionally followed by a note). The release owner sets it at the pin and clears it once the real ship has started:

```sh
# pin: freeze main at its current head, and let the train take enqueued PRs back out of the queue
gh variable set RELEASE_FREEZE --body "$(gh api repos/{owner}/{repo}/commits/main --jq .sha) 0.128" && gh workflow run merge-train.yml --ref main
# after the real ship's preflight job has passed: lift it, and let the train pick up what waited
gh variable delete RELEASE_FREEZE && gh workflow run merge-train.yml --ref main
```

While it is set, the [merge train](../../.github/workflows/merge-train.yml) merges and enqueues nothing: every
`merge:ready` PR keeps its label and waits, a PR already in GitHub's merge queue or waiting for it through auto-merge
is taken back out (that dequeue does not eject it), and the train's run summary names the freeze. Lanes need no
message and labels need no removal. Every `release.yml` dispatch except `receipts_only`, `feed_only` and `eyes_only`
refuses while `RELEASE_FREEZE` names anything but main's HEAD; if that happens, gate the new head and pin again, or
revert what merged. A release PR that must land during the freeze (a client stamp, a revert) means a new pin:
clear the freeze, merge it, gate the new head and set the freeze to it. Check `gh run list --workflow merge-train.yml
--status in_progress` after pinning: a train run that picked before the variable was set can still land one PR.

## The release workflow

[`.github/workflows/release.yml`](../../.github/workflows/release.yml) runs [`ship.sh`](#shipsh) on a GitHub runner,
started by manual dispatch on `main`. A `release` concurrency group lets only one run (or gate) at a time. Inputs:

| Input | Default | Meaning |
|---|---|---|
| `version` | required | Release version for the changelog and tag, such as `0.123`; also ship.sh's `--label` |
| `sha` | none (main's HEAD) | [A pinned release head](#shipping-a-pinned-sha): a full sha on `origin/main`, newer than the last release tag. Every job uses it; no freeze is needed. Not with `feed_only` or `eyes_only` |
| `dry_run` | **true** | `ship.sh --no-switch`: every step for real except the backup and the activation, checked against the build that stays live. Stage skips `install.sh`, so the host's unit files and timers stay as they are. No receipt is needed and publish does not run. The label is `<version>-rehearsal`. The staged release directory and its dependencies stay on the host; a later real ship of the same build reuses them. It deletes nothing on the host except the rehearsal's own scratch directory, which it created |
| `date` | today (UTC) | The release date compiled into the changelog page and `CHANGELOG.md`. The page is part of the web build, so a real ship on a later day than its dry run of the same head must pass the dry run's date, or the staged build differs and stage refuses to overwrite it |
| `accept_host_codes` | none | ship.sh's `--accept-host-codes`, such as `halted` for a release that fixes a halted world |
| `unload_still` | none (no change) | ship.sh's `--unload-still`. `1` lets still worlds leave memory from this release on: right before the activation, `install.sh unload-still production 1` writes `<data>/launcher-settings.json`. The reload starts a new launcher, and it reads the file. The conf is not touched, so the drift guard stands. A dry run only says what it would write. Roll back with `-f unload_still=0`, which removes the file at the next release's activation. A code rollback leaves the file in place (a build from before 0.130 does not read it). On the host, `bash /srv/sim-worlds/production/tools/world-launcher/deploy/install.sh unload-still production 0` followed by `systemctl reload sim-worlds@production` does the same at once |
| `eyes` | **gpu-runner** | Where the browser checks (probe, walks, poster, stall) run. `gpu-runner`: [`ship/eyes.mjs`](#the-eyes) in the workflow's **eyes** job on a `souls-timed` runner with its GPU; `laptop`: the same script on a GPU workstation, started by hand. Both are handed over by commit status, and ship.sh runs `--no-eyes`. `runner`: on the GitHub runner, as before; it has no GPU, so they fail there (below) |
| `v2` | **true** | Also release Engine v2 at the same sha, beside today's system (the **v2** job: release-v2.yml, called). `false` releases today's system alone |
| `reseed` | none | Engine v2's reseed of Eden on this build, after the stage and before the move: `fresh`, or a label to resume one. A dry run runs only its pre-check. Undo: `rollback-v2.yml -f reseed=<label>` |
| `receipts` | `receipts-v<version>` | A GitHub release holding the head's publishable `release-receipt.json` |
| `accept_exceptions` | false | The receipts release also holds the maintainer's [`accepted-exceptions.json`](#accepted-exceptions); the gate may be blocked only by what it accepts, exactly |
| `receipts_only` | false | Run only preflight and the receipts check for this head, then stop: no production environment, no secret, no ssh. Any branch, so a test cut can use it |
| `feed_only` | false | Post the feed item of `version`, a release already live and tagged `v<version>`, and stop. The **feed** job (production environment, `main` only) checks out the tag with this workflow's `release-client.mjs`, which compares with the release before the tag. Idempotent: the item's link is its id. `dry_run` does not apply |
| `eyes_only` | false | Run only the walks, poster and stall on the GPU runner against the live build, with their verdicts, then stop: no probe, no handover, no environment, no secret, nothing staged. Any branch, so a change to the eyes can be tried before it merges |

```sh
gh workflow run release.yml --ref main -f version=0.123                   # dry run: nothing goes live
gh workflow run release.yml --ref main -f version=0.123 -f dry_run=false  # the release; its eyes job runs the browser checks
gh workflow run release.yml --ref main -f version=0.123 -f feed_only=true # the feed item alone, for a live, tagged release
gh workflow run release.yml --ref main -f version=0.130 -f dry_run=false -f unload_still=1  # the release that turns unloading on (rollback: unload_still=0)
# eyes=laptop only: on the GPU workstation, with the dispatched head and run id (the run's summary prints this line):
node tools/world-launcher/deploy/ship/eyes.mjs --sha <head, 40 hex> --run <run id> --label 0.123
```

Its jobs:

1. **preflight**: the required secrets and variables exist (it names any that are missing), the head is `main`, the
   tag does not exist yet, the inputs are sane. With `sha`, that commit passes `release-pin.mjs check` and is checked
   out; it is the job's `sha` output, which every later job reads. Then the client check
   (`tools/world-launcher/deploy/ship/release-client.mjs check`): it refuses a head whose client is stale or not
   stamped (eden-sync's pull request has not merged yet), and `stamp.mjs --check` must pass.
2. **ship**: in the `production` environment (limited to `main`). It installs, pulls media, installs Chromium at a
   known `PLAYWRIGHT_BROWSERS_PATH`, builds the Mars web overlay (`MARS_WEB_SRC`: the viewer's static site from this
   commit plus the static manifests, Draco decoders and campus model from the public origin), writes the probe god
   folder from `SIM_PROBE_GOD_JSON`, and for a real ship downloads the receipts and combines them
   (see below). Then `ship.sh --label <version> --sha <head>` (with `--no-switch` for a dry run). Its output
   is filtered so no IPv4 literal is printed; the host itself is a secret, so the log masks it.
   With `eyes=gpu-runner` or `laptop` the job waits up to 20 minutes for the eyes' probe before ship.sh, and up to 45
   minutes for their verdict after it. Both waits fail closed: no pass, no publish. A stop once the host activation began (other than
   the host's own refusal) is reported as "live state unknown", with the rollback command. Once `STEPS.txt` records
   `activate ok` and `healthz ok`, a real ship posts the release item to the site feed (`release-client.mjs feed --ssh`,
   which posts on the host's loopback unless the item is already there), before the eyes' verdict and whatever it is.
   A failed post leaves the release live and prints the `feed_only` command to retry. A real ship whose browser checks
   then fail is live, and the job fails; the summary prints the [rollback](#rollback-without-ssh) command.
   Before it, for a real ship or `receipts_only`, the **receipts** job (no environment, no secret) downloads the receipts
   and checks them for the head with `root-release.mjs receipt`, or `accepted` with `accept_exceptions`; a refusal stops
   the run before anything touches the host.
3. **eyes** (`eyes=gpu-runner`, or `eyes_only`): [`ship/eyes.mjs`](#the-eyes) on a `souls-timed` runner, beside
   the ship job, with `--gpu hardware`. With `v2=true`, ship and eyes start only after **v2-move** has passed
   ([the order](#a-patch-release-in-one-run)).
4. **v2**, **v2-move** and **eden-check** (`v2=true`, the default): Engine v2's release at the same sha
   ([a patch release in one run](#a-patch-release-in-one-run)); release-v2.yml, called to stage and then to move
   before the ship and eyes jobs start, with its own tag and changelog steps left to publish; then one read of Eden's
   page.
5. **feed** (`feed_only` only): the release item of an already-tagged release, as above.
6. **publish** (real ships only, once ship, v2-move and eden-check passed): compiles `changes/` into [`CHANGELOG.md`](../../CHANGELOG.md), tags `v<version>` on
   the shipped commit, creates the GitHub Release and opens the changelog commit as a pull request (branch
   `release/changelog-<version>`, as `publish.yml` does). The `main` ruleset requires checks and the merge queue, so
   nothing in the release pushes to `main` directly; the pull request merges through the queue.

**Receipt.** The workflow runs no gate: one full gate per head runs through `gate.yml` or the laptop, and the V7 walk
needs Playwright Chromium on a hardware GPU, which the runner lacks. The raw gate and V7 receipts carry device paths, so they never
leave the machine. The release owner derives the publishable release receipt from them. It holds only shas, the build
id, statuses, counts, timestamps and the sha256 of each raw receipt, and `ship-receipt.mjs` refuses to write it unless
it passes the publication check. The ship job checks it again, and ship.sh's preflight verifies it for the exact head
(`root-release.mjs receipt`). The host is masked in every log even when `SIM_DEPLOY_HOST` is a variable.
For a blocked gate the release receipt also lists the gate's count blocker lines and its removed and skipped tests by
step and id, so the workflow can match [accepted exceptions](#accepted-exceptions) without the raw receipt (#2262).

**Shipping a gate blocked only by accepted exceptions, with no ssh (#2262).** The release owner derives the release
receipt on the laptop from the gate and laptop V7 receipts, uploads it with `accepted-exceptions.json` (after Gene's
yes, `accepted_by: maintainer`) to the receipts release, checks, then ships:

```sh
gh release create receipts-v0.127 --prerelease --title "receipts 0.127" release-receipt.json accepted-exceptions.json
gh workflow run release.yml --ref main -f version=0.127 -f receipts_only=true -f accept_exceptions=true   # nothing touches production
gh workflow run release.yml --ref main -f version=0.127 -f dry_run=false -f accept_exceptions=true       # then eyes.mjs as above
```

```sh
node tools/test-harness/ship-receipt.mjs receipt.json v7-receipt.json --public release-receipt.json
gh release create receipts-v0.123 --prerelease --title "receipts 0.123" release-receipt.json
```

**Evidence.** The run's artifact `ship-<label>` holds only result files that pass `tools/proof/publication.mjs`
(`STEPS.txt`, `POSTLIVE.txt`, `ship-result.json`, `rehearse.json`, the check verdicts). `ship.log` and the raw logs
stay on the runner, since tools tee'd into them can name the host. The step summary shows `ship-result.json`.

The historical dual-stage command (`ship-dual-stage.sh`) is no longer run by the workflow.

### The eyes

The GitHub runner has no GPU, so Chrome draws WebGL in SwiftShader, and the browser bars measure the emulator, not the
release (#1438). The first 0.121 dry run on the runner drew the stall page at about 2.7 fps, with 8 gaps over 1 s; the
laptop drew about 2300 frames with a 200 ms worst gap against the same live build. Phone arrivals took 15 to 43 s
there against 2 to 3 s. The same laptop with `--disable-gpu` and SwiftShader fails stall the same way. So the probe,
the walks, the poster and the stall run on a GPU workstation, over plain HTTPS, with exactly ship.sh's commands and
`checks.mjs`'s bars. They need no ssh.

They run in the workflow's **eyes** job on a `souls-timed` runner (`eyes=gpu-runner`, the default), or on a workstation
(`eyes=laptop`). In 0.127 the workstation was throttled: live soul.game and a blank page both drew at 3 to 5 fps, so
stall failed a healthy build. The runner has an NVIDIA GPU; there `eyes.mjs --gpu hardware` launches Playwright's own
Chromium (Ubuntu 22.04 build, installed in the job's per-run directory) with each flag set of
[`ship/browser.mjs`](../../tools/world-launcher/deploy/ship/browser.mjs) `GPU_CANDIDATES` in turn, reads its WebGL renderer,
logs `gl renderer: <vendor> / <renderer> (hardware, <flags>)`, and gives every check the first hardware one
(`SHIP_GPU`), with `--disable-software-rasterizer`. No hardware renderer fails eyes; SwiftShader is never used. The
probe's god folder comes from the `SIM_PROBE_GOD_JSON` secret of the `production` environment, so the job runs in that
environment (environment secrets reach no job outside it; it is limited to `main`). It reads only that secret, writes it
in its per-run directory, which it removes at the end, and holds `statuses: write` for `release/eyes` and `actions: read` for the run. If its setup fails
before eyes answers, it posts `release/eyes` failure, so the ship job stops instead of waiting; an eyes job that starts after its run's ship already stopped exits at once. When the ship job stops for "no eyes", cancel that run (`gh run cancel <id>`) before dispatching again: a queued eyes job holds the `release` concurrency group. Its artifact
`eyes-<label>` holds `gl.json`, `eyes-result.json` and the verdicts that pass the publication check. `eyes_only=true`
runs `eyes.mjs --checks-only --gpu hardware`: the walks, poster and stall against the live build, with no run, probe or
secret.

`ship/eyes.mjs --sha <sha> [--run <id>]` and the ship job meet through commit statuses on the release sha
([`ship/handover.mjs`](../../tools/world-launcher/deploy/ship/handover.mjs)). Every description carries the run id, so a
status from an earlier run or attempt never counts (`<run>` is `<run id>.<attempt>`, since a re-run keeps the id):

| Who | Context | State and description | Meaning |
|---|---|---|---|
| job | `release/ship` | pending `run=<run> mode=<ship\|no-switch> waiting-for-eyes` | about to run ship.sh `--no-eyes` |
| eyes | `release/eyes` | pending `run=<run> ready` | the probe is watching (expecting `we-<sha12>`, or the live build for a dry run) |
| job | `release/ship` | success `run=<run> released`, or failure `run=<run> stopped: …` | activated (or skipped it, `--no-switch`), or stopped before |
| eyes | `release/eyes` | success `run=<run> pass`, or failure `run=<run> fail: <checks>` | the verdict |

While it waits, eyes re-posts `ready` every minute and fails at once if its probe exits. Right before the activation,
ship.sh's `SHIP_PREACTIVATE_CMD` checks that the newest `release/eyes` status for the attempt is `ready` and under
3 minutes old; otherwise nothing goes live. If the `released` status cannot be posted after a real
activation, the job records it, retries once and goes on; it never reports that as "before the release". Status
details are reduced to `[A-Za-z0-9 ()=.,:_-]`, so no path or stack trace reaches GitHub; a failed probe names the bar
items it missed, such as `probe(noBuild=2)`.

Eyes refuses a run whose head is not `--sha` (for a pinned-sha release, whose title does not name it), or that is not
`release.yml`. It skips an earlier run's or attempt's
waiting status and keeps looking. A failure, an interrupt or a crash posts
`fail`, never `pass`, and lets the probe stop and remove its edits first. A ship that stops before the release fails eyes without walks. Outputs, `probe/report.json`
included, go to `.local/ship/<label>-eyes/` (on the runner, the job's per-run directory), with the bar alone in `probe-bar.json`. With `eyes=runner`, the run's
artifact carries `probe-bar.json` too.

### Rollback without ssh

```sh
gh workflow run rollback.yml --ref main -f build=<we-previous> -f from=<we-live> [-f dry_run=true]
```

[`rollback.yml`](../../.github/workflows/rollback.yml) runs in the `production` environment, in its own
`rollback` concurrency group, so it never queues behind a release's verdict wait. It runs [`deploy/rollback.sh`](../../tools/world-launcher/deploy/rollback.sh), which does exactly what
ship.sh's `ROLLBACK.txt` says: the previous release's own `activate.sh production <dir> --reload`, then public healthz
on that build with every registered world. It refuses, changing nothing (exit 80), unless the live build is `from`,
the host's `production.previous` is `build`, and `releases/<build>` is staged. When the host is already on `build` it
only verifies. It never touches a backup, a database, the registry, auth or host settings, and it deletes nothing.
A code rollback leaves `<data>/launcher-settings.json` as it is: builds before 0.130 ignore it, and any later 0.130+ build obeys it.

The site's public changelog page (`<base>/changelog`, currently `https://soul.game/changelog`) is `CHANGELOG.md`
rendered into the web build (`apps/web/changelog.html`, `apps/web/src/changelog-page.ts`). So that the page shows the
release being shipped, the ship job first compiles the shipped fragments into a copy outside the tree
(`tools/changelog/compile.mjs --out`) and the build renders that copy (`SIM_CHANGELOG_FILE`); the tree stays exactly
HEAD. Publish then writes the same section, with the same date from preflight, into the committed `CHANGELOG.md`. A
laptop `ship-dual-stage.sh` run renders the committed `CHANGELOG.md` unless you set `SIM_CHANGELOG_FILE` the same way.
Beside it, the release owner writes the release proof manifest (`compile.mjs --proof-manifest release-proofs.json --range v<previous>..<sha> --version <v>`: each merged PR with a proof clip, its clip and meta links, tier and author) and attaches it to the GitHub Release (`gh release upload v<v> release-proofs.json`); it never changes the changelog.

Configuration lives in GitHub, never in the repository; preflight names whatever is missing:

| Name | Kind | Purpose |
|---|---|---|
| `MODAL_TOKEN_ID`, `MODAL_TOKEN_SECRET` | repository secrets | the remote gate (`gate.yml`) |
| `SIM_DEPLOY_HOST`, `SIM_DEPLOY_USER` | variables (or secrets) | SSH target of the production host |
| `DEPLOY_SSH_KEY`, `SIM_DEPLOY_KNOWN_HOSTS` | `production` environment secrets | SSH key and the host's known-hosts entry |
| `SIM_PROBE_GOD_JSON` | `production` environment secret | god file of the release-probe world; the ship job refuses to run without it |
| `SIM_ORIGIN` | optional variable | public origin, default `https://soul.game` |
| `MODAL_CLIENT_VERSION` | optional variable | pip pin for the Modal client |

Outside the workflow, the scripts read the same variables from the environment or from an untracked `deploy.env` at
the repository root (copy [`deploy.env.example`](../../deploy.env.example); the environment wins). Loaders:
`tools/world-launcher/deploy/deploy-env.{sh,mjs}`.

## ship.sh

```sh
tools/world-launcher/deploy/ship.sh --label <version> --sha <full sha> [--dry-run | --no-switch] [--from <step>] [--out <dir>] [--accept-host-codes <code,...>] [--unload-still <0|1>]
```

It asks nothing: ssh runs in batch mode, and it never prompts. Before the release is live, any failure stops the run.
Afterwards, a failed check is recorded and the later checks still run, so the owner decides with all the evidence.

| Option | Meaning |
|---|---|
| `--label <version>` | The release, such as `0.123`. Names the output folder and the backups (`pre-r0123-production-<time>`). |
| `--sha <full sha>` | The commit to ship. It must be HEAD of a clean tree and an ancestor of `origin/main`. |
| `--dry-run` | Prints every step and its commands. Nothing remote is touched and nothing is written. Exits 1 when a guard would stop a real run. |
| `--no-switch` | Runs every step for real except the backup and the activation: snapshot, stage, rehearse, the probe (expecting the live build), healthz of the live build, walks, poster, stall and cdn-walk. Nothing goes live, so there is nothing to back up or roll back. `host-activate.sh` never runs, and stage skips `install.sh` (`SIM_RELEASE_NO_INSTALL=1`), so no unit file or timer changes. A resume keeps the mode its run started in (`STEPS.txt`). Receipts are checked when `SHIP_RECEIPTS` is set and never required. `ship-result.json` says `rehearsed` (or `rehearsed-with-failures`); exit 0 only when every step passed |
| `--no-eyes` | Skips the browser steps (probe-start, probe-check, walks, poster, stall), recording each as `skipped-no-eyes` in `STEPS.txt`; a GPU runner or workstation runs them with [`ship/eyes.mjs`](#the-eyes). `SHIP_PROBE_CLI` is then not required. `SHIP_PREACTIVATE_CMD`, when set, runs right before the activation (or its `--no-switch` skip) and its failure stops the run with nothing changed. `SHIP_RELEASED_CMD` runs where the probe would be told the release is done; its failure is recorded as `released-hook` and the run goes on. The mode in `STEPS.txt` gains `-no-eyes`, and a resume keeps it |
| `--from <step>` | Resumes at `snapshot`, `stage`, `rehearse`, `backup`, `probe-start`, `healthz`, `walks`, `poster`, `stall` or `cdn-walk`, with the same `--out`. Activation always follows a fresh probe, so resume it `--from probe-start`. The guards run on every resume. |
| `--out <dir>` | Output folder (default `$SHIP_OUT_ROOT/<label>`). A folder that already holds a run is refused without `--from`. |
| `--accept-host-codes <code,...>` | The snapshot normally needs public healthz `hostOk`. With this list it passes while `hostOk` is false only if every `hostCodes` entry is listed, such as `halted` for a release that fixes a halted world. The list is printed and recorded in `snapshot.json` (`acceptedHostCodes`); any other code still refuses, and the drift checks compare `hostCodes` too. |
| `--unload-still <0\|1>` | Right before the activation, after the drift check and the pre-activation check, `1` writes and `0` removes the host's `<data>/launcher-settings.json` (`install.sh unload-still`). The reload starts a new launcher, and it reads the file. The conf is not touched. `install.sh` refuses, and the run stops with nothing activated, when the conf sets `--unload-still` itself or reads another `--data`. Every stop after the write says what the file now holds and prints the command that reverts it. A refused activation (exit 80, or 82) puts the file back as it was. After the activation, the healthz step checks that the new launcher logged `unload-still N (...)`; a missing line is the named warning `unload-still-log` (a `::warning::` annotation and a line in `POSTLIVE.txt`). It is never a failed check, so the release still publishes, and never a rollback. The journal is read from a minute before the activation. ship.sh reads the old file before writing, and fails closed (`nothing changed`) when it cannot. `--dry-run` and `--no-switch` only say what they would write. |

There is no host option. The host and operator paths come from the environment or the untracked `deploy.env`:

| Variable | Default | Used for |
|---|---|---|
| `SIM_DEPLOY_HOST`, `SIM_DEPLOY_USER` | none / `root` | SSH target of the production host. ship.sh's own lines, the dry-run plan and `ROLLBACK.txt` never name it. Tools tee'd into `ship.log` can (`release.sh` prints its upload target, ssh its errors), so keep `ship.log` private |
| `SHIP_RECEIPTS` | none; required | Folder holding the publishable `release-receipt.json` (`ship-receipt.mjs --public`), or the gate's `receipt.json` and `ship-receipt.json`, for this commit |
| `SHIP_EXCEPTIONS` | none | An [accepted-exceptions](#accepted-exceptions) file: the preflight then passes a blocked gate whose every blocker it covers |
| `SHIP_PROBE_CLI` | none; required | God folder of the [release-probe world](#the-release-probe-world) |
| `PLAYWRIGHT_BROWSERS_PATH` | none; required | Browsers folder. Preflight checks that it actually holds a Chromium executable |
| `SHIP_ORIGIN` | `https://soul.game` | Public origin |
| `SHIP_WALK_SLUGS` | `eden mars-college-2026 mars-college-2027` | Worlds for the walks and the cdn-walk |
| `SHIP_PROBE_PAGE`, `SHIP_POSTER_PAGE` | `/w/eden/` | Pages for the probe, and for the poster and stall |
| `SHIP_OUT_ROOT` | `.local/ship` | Parent of the output folder |
| `SHIP_PROBE_READY_S` | `600` | How long to wait for the probe to be ready |
| `SHIP_HOST_MEMINFO` | `/proc/meminfo` | The host's memory figures for the rehearsal's cap (a test seam) |
| `SHIP_HOST_ROOT`, `SHIP_HOST_DATA`, `SHIP_HOST_CONF`, `SHIP_HOST_UNIT`, `SHIP_HOST_TMP` | `/srv/sim-worlds`, `/srv/sim-worlds-data/production`, `/etc/sim-worlds/production.conf`, `sim-worlds@production`, `/tmp` | Paths on the host, passed to its scripts as arguments |
| `SIM_PREBUILT_WEB_ROOT`, `MARS_WEB_SRC` | see [release.sh](#releasesh) | Read by `release.sh` |

| Step | What it does | On failure |
|---|---|---|
| preflight | Local guards: the host is set, the tree is clean, HEAD is `--sha`, the commit is on `origin/main`, the gate and ship receipts are clean for it (or blocked only by [accepted exceptions](#accepted-exceptions)), the probe folder and Chromium exist, every tool is present | Refused; nothing remote ran |
| snapshot | Public healthz and read-only host metadata: stage link, config hash, registry identity, every database by name (`body-collections.sqlite` too), keeper. Writes `ROLLBACK.txt` | Stops |
| stage | `release.sh production --no-activate` at base `/`; verifies the manifest locally and on the host; compares the host with the snapshot | Stops |
| rehearse | `ship/host-rehearse.sh` on the host: boots a copy of every world's database with the staged tree (`boot-rehearsal.mjs`, 1200 ticks, fake minds, memory-capped scope, read-only on production; no database content leaves the host). The copies live in a `mktemp -d` directory of the run's own under `SHIP_HOST_TMP`, removed with everything in it when the run ends; nothing else is deleted. The scope keeps 3 GB free (the launcher's wake floor is 2.5 GB) and the rehearsal has `oom_score_adj` 1000. Every registered world must pass (an unreadable result is a stop, never a pass); a fork other than Eden's, or an unregistered data directory, is approximate and reported only. A boot over 60 s is flagged slow. Writes `rehearse.json`; the activation requires a passing one for this build | Stops |
| backup | Row-verified compact copy of every database, `quick_check` on each, the same filenames as the snapshot | Stops |
| probe-start | Starts `release-probe.mjs` and waits for `<out>/probe/ready` | Stops |
| activate | Checks that the snapshot and backup are under an hour old and that nothing drifted, then runs `ship/host-activate.sh` on the host: one `activate.sh --reload`, one refresh of host health with the timer's own oneshot (`systemctl start sim-worlds-health@<stage>.service`, so a code recorded before the activation can't fail it), and a health check | Stops and reports the host's exit (below) |
| probe-check | Reads the probe's exit | 3 stops (the release rolled back: a watched page ended on another build). Anything else is recorded and the run continues. A watched page that answered an error when the probe started (a world that is down until this release fixes it) is retried every 5 s and marked when it first loads; one that never loads, or never names a build, is `notLoaded` or `noBuild` in `probe/report.json`: exit 1, never a rollback. A page the new engine runs opens no world socket: its build is the site's (`/__sim/healthz`), and its v2 stream must advance from its mark to the end with no reader error, else `streamStuck` (exit 1). A socket that closed and never resumed is named in the bar (`notResumedAt`, carried in the eyes' `probe-bar.json`). A watcher's error pages before it is watched are reported as `errorPagesBeforeReady`, not counted against the release; fresh arrivals always count |
| healthz | Public healthz reports this build, every world and `hostOk` | Stops |
| walks | `ship/walk.mjs` on desktop and phone at dpr 1 and 2, then `checks.mjs walks` | Recorded |
| poster | `ship/poster.mjs` three times, `poster-count.py`, `checks.mjs poster` | Recorded |
| stall | `ship/stall.mjs` four times, `checks.mjs stall` | Recorded |
| cdn-walk | `tools/cdn/cdn-walk.mjs` on the same worlds | Recorded |

The output folder holds `STEPS.txt`, `ship.log`, `POSTLIVE.txt` (each post-live check and its exit), each step's logs and
`ship-result.json`: `live`, `live-with-failures` or `stopped`. The exit is 0 only when every step passed. `ROLLBACK.txt`
has the manual rollback, with the host as `$SIM_DEPLOY_HOST`.

The activation's stop reports what the host's exit says, and `ship-result.json`'s detail names that exit:

| Exit | What happened | What is live |
|---|---|---|
| 80 | A guard on the host refused | The previous build; nothing changed (with `--unload-still`, ship.sh first puts `launcher-settings.json` back as it was, and says so) |
| 81 | The activation or its health check failed; the rollback returned success | The previous build; confirm with healthz |
| 82 | The activation failed; the stage link is on the previous build, because `activate.sh` rolled back or never moved it | The previous build by the link; confirm with healthz |
| 90 | The activation failed and the rollback failed | Unknown; act now |
| 91 | The activation failed and the stage link is neither build; no further change | Unknown; read the link and healthz |
| other | ssh dropped or the script died; the host may have rolled back or be rolling back | Unknown; read the link and healthz |

`--from snapshot` keeps the earlier `snapshot.json` beside the new one and refuses once this commit is live, so it can't
name the candidate as the previous build or overwrite `ROLLBACK.txt`. A resume from there takes a fresh backup and probe too.

**A keeper change blocks the next release.** `--reload` keeps the old keeper running, so after a release that changes
`keeper.mjs` the next `ship.sh` refuses (`keeper source differs`, `keeper, source or active build drifted`) until a planned
`--restart`. That is the safe failure. **`SHIP_HOST_DATA` is only partly honoured:** it reaches the snapshot and the activation,
but `compact-backup.sh` has its own hard-coded data path.

### Accepted exceptions

A gate can be `blocked` only by something the maintainer accepts, such as V6 steps reworded in place or a new test
that skips only on Modal. The receipts stay exactly as the tools wrote them. The release owner writes
`accepted-exceptions.json` in the private release folder, never in git, and passes it as `SHIP_EXCEPTIONS` (the release workflow takes it from the receipts release instead):

```json
{ "schema": "accepted-exceptions/1", "gate_sha256": "<sha256 of the gate's receipt.json>", "cut": "<full candidate sha>",
  "accepted_by": "maintainer", "date": "YYYY-MM-DD",
  "exceptions": [{ "kind": "removed", "tests": [{ "step": "V6-party", "id": "<id exactly as the receipt lists it>" }], "reason": "…", "ref": "#2149" }] }
```

The preflight (`root-release.mjs accepted`) reads `receipt.json` and `release-receipt.json` (or `ship-receipt.json`)
from `SHIP_RECEIPTS`, or `release-receipt.json` alone when the folder has no `receipt.json`, as in the
[release workflow](#the-release-workflow) (`accept_exceptions`). It passes only when the file names that receipt's sha256 and this cut, `accepted_by` is
`maintainer`, and the `removed` and `unexpectedSkips` lists match the receipt's exactly. It prints each accepted entry.
Then the usual verdict runs as if those entries were gone. New failures, any other gate blocker, a failing V7 and a
missing raw-receipt hash still refuse, even when listed. The release owner writes `accepted_by` as `PENDING-GENE`
and changes it only on Gene's yes.

Not done here: publishing new CDN assets first, the uncut live clip, the changelog PR, the tag and the GitHub Release.

**Eyes' browser.** `release.sh`'s stage gives Eyes the Chromium the release's Playwright expects (#1340). After the
dependencies are installed, `ship/eyes-install.sh` reads the running keeper's `EDGE_EYES`, `PLAYWRIGHT_BROWSERS_PATH` and
`EDGE_EYES_CHROME`, and only those. With Eyes on, it runs `eyes-browser.mjs --install` as the worlds' user. That installs
exactly the expected revision when it is missing, with the release's own Playwright CLI and `PLAYWRIGHT_SKIP_BROWSER_GC=1`,
so no installed revision is ever removed. It then checks that Eyes launches Playwright's own Chromium. A failed install
or check never stops a release: a network hiccup must not hold back the rest of it. It prints
`WARN edenEyes: degraded (<reason>)`, which ship.sh records as `edenEyes` in `ship-result.json` and in its closing summary. The
Eyes worker then retries every 30 minutes on its own. Under `SIM_RELEASE_NO_INSTALL=1` (a `ship.sh --no-switch` dry
run) the step only checks and reports what a real ship would install; it writes nothing to the live browsers folder.
The public `/v1/edge/view/status` carries only a short code and reason (`no-browser: expected chromium-1248`); paths
and the install command go to the world log. A release whose revision is already installed downloads nothing
([Eyes](../architecture/souls.md#eyes)).

Tests run the whole command against a fake host, with the remote block under an empty environment:
`node --test tools/world-launcher/ship-root.test.mjs`.

## ship-dual-stage.sh (historical)

The old dual-stage command, kept for the workflow above. Do not run it on the root-only host.

```sh
tools/world-launcher/deploy/ship-dual-stage.sh --label <n> [--dry-run] [--from <step>] [--no-probe] [--exclude-world <slug>] [--out <dir>]
```

| Option | Meaning |
|---|---|
| `--label <n>` | Release label: letters, digits, `-` and `_`. Names the backups (`pre-r<n>-<stage>-<time>`) and the output folder. |
| `--dry-run` | Prints every step with its exact commands. Nothing runs and the host is not contacted. Exits 1 when preflight would stop a real run. |
| `--from <step>` | Resumes at `<step>` after a fix, with the same label and outputs; earlier steps are skipped. |
| `--no-probe` | Skips the three live-probe steps. |
| `--exclude-world <slug>` | Leaves one `/worlds/w/<slug>/` world out of the arrival walks (repeatable). Unknown slugs fail. Backups, probe and activation are unchanged. |
| `--out <dir>` | Output folder (default `$SHIP_OUT_ROOT/<label>`). |

Environment:

| Variable | Default | Used for |
|---|---|---|
| `SIM_DEPLOY_HOST` | none; required | SSH target of the production host (an SSH config alias works); `SIM_DEPLOY_USER` (default `root`) is prepended. Also read by `release.sh` |
| `SHIP_ORIGIN` | `https://sim.eden.art` | Public origin the probe and walks load |
| `SHIP_PROBE_CLI` | `.local/release-probe` | God folder of the release-probe world (below) |
| `SHIP_LEGACY_RELEASE_FILE` | `.local/ship/LEGACY-RELEASE` | File that records the active legacy build after activation |
| `SHIP_OUT_ROOT` | `.local/ship` | Parent of the output folder |
| `SHIP_PROBE_READY_S` | `600` | How long to wait for the probe to be ready |
| `MARS_WEB_SRC` | `.lane/mars-web` | Mars web asset overlay (see `release.sh`) |

Steps, each checked by `ship/checks.mjs`:

| Step | What it does | Pass when |
|---|---|---|
| preflight | Local only: clean tree, `node_modules`, Mars web assets, every ship tool present, the probe god folder, an unused output folder | nothing is missing |
| backup | Copies `ship/compact-backup.sh`, `ship/compact-copy.py` and `ship/quick-check.mjs` to the host; makes a row-verified compact copy of every production and legacy database (`/srv/sim-worlds-data/release-backups/pre-r<n>-<stage>-<time>`); runs `PRAGMA quick_check` on each | every copied row matches its source; every database `ok` |
| legacy-upload | `release.sh legacy`: builds and uploads `we-<sha12>-root` without activating it | exit 0 |
| probe-start | Starts `release-probe.mjs` in the background (desktop and phone pages, god CLI edits in the probe world, `--expect-build we-<sha12>`); waits for `<out>/probe/ready` | ready in time |
| release | `release.sh production --reload` | exit 0 |
| legacy-activate | `sha256sum -c FILES.sha256` in the legacy release, `activate.sh legacy <release> --reload`, then writes the build to `SHIP_LEGACY_RELEASE_FILE` | exit 0 |
| released | Touches `<out>/probe/released`; the probe watches 60 s more | — |
| probe-check | Reads the probe's exit | 0 = pass; 1 = visitor bar missed (the release is live); 3 = the release rolled back |
| walks | `ship/walk.mjs`: a fixed set of worlds on desktop at dpr 1 and 2, a smaller set on a phone | every arrival, 0 errors, 0 resyncs, picks ok |
| poster | `ship/poster.mjs` three times on a phone, then `ship/poster-count.py` | a world frame every run, never blank after it |
| stall | `ship/stall.mjs` four times on a phone | no frame gap over 1 s |
| cdn-walk | `tools/cdn/cdn-walk.mjs` on three live pages, desktop and phone | PASS |

Before the first change on the host, ship-dual-stage.sh reads the current and previous stage links and writes the rollback
commands to `<out>/ROLLBACK.txt`. The output folder also holds `STEPS.txt` (one line per step), `ship.log`, and each
step's logs, JSON and screenshots. Any failure stops the run: it prints what is live at that moment, the
rollback commands and the `--from` that resumes. It never rolls back by itself; `activate.sh` already does that for a
failed handover, and probe exit 3 reports it.

Its tests stub every external command: `node --test tools/world-launcher/ship.test.mjs` (`SHIP_TEST=1` with `SHIP_SSH`,
`SHIP_SCP`, `SHIP_NODE`, `SHIP_PYTHON`, `SHIP_RELEASE_SH` and `SHIP_BUILD`).

## release.sh

```sh
tools/world-launcher/deploy/release.sh [staging|production|legacy] [--no-activate] [--restart|--reload]
tools/world-launcher/deploy/release.sh [staging|production|legacy] --local <absolute dir>   # assemble only
```

It runs from a clean checkout (`git status --porcelain --untracked-files=no` empty) and:

1. **Assembles** `we-<sha12>` (or `we-<sha12>-root` for `legacy`) in `.lane/release/<build>`: `git archive HEAD`
   (committed files only, so no `.env`, data or keys), `BUILD`, and the web app built with `--base /worlds/` (`/` for
   legacy). An earlier local copy is moved aside, never deleted.
2. **Checks the build**: every asset URL is under the base; with the CDN on, the bundle carries the CDN origin and a
   `cdn-manifest-*.json`; the Eden experience pin (`VITE_EDEN_EXPERIENCE_WORLD_IDS`) is compiled in. Hashed assets get
   `.br`/`.gz` siblings (`precompress.mjs`).
3. **Adds the Mars web assets** from `MARS_WEB_SRC` (default `.lane/mars-web`; `tools/playtest/arena/assets-overlay.mjs
   <dir>` builds one from the public site). `/modular` is linked to the commit's own `mars/viewer/public/modular`.
   For `legacy` it writes `FILES.sha256` over every file.
4. **Writes `RELEASE-MANIFEST.json`** (`release-manifest.mjs snapshot`): every file, symlink and mode.
5. **Uploads** to the host with `rsync --link-dest` against the stage's current release. A directory that already
   holds the same build is reused only when its manifest matches and `release-manifest.mjs verify` passes; a partial
   or different upload is refused, never overwritten. Use a new commit instead.
6. **Installs** (`install.sh`, idempotent; not for legacy) and the server's Linux dependencies
   (`pnpm install --frozen-lockfile --filter @souls/server...`) as the `simworlds` user.
7. **Activates** with `activate.sh` unless `--no-activate` (legacy is never activated by release.sh; ship-dual-stage.sh does it).
   Production refuses to activate without `/etc/sim-worlds/production-auth.env` ([auth](../operations/auth.md)).

release.sh never prunes local or remote releases. Focused check: `node --test tools/test-harness/release-no-delete.test.mjs`.

| Variable | Default | Effect |
|---|---|---|
| `SIM_DEPLOY_HOST`, `SIM_DEPLOY_USER` | none / `root` | SSH target of the production host |
| `SIM_WORLDS_BASE` | `/worlds` | Production path prefix |
| `SIM_RELEASE_NO_INSTALL` | `0` | `1` stages without `install.sh` (units, timers, `daemon-reload`); dependencies are still installed. `ship.sh --no-switch` sets it |
| `SIM_ASSETS_CDN_ENABLED` | `1` | `0` builds without the asset CDN for one release; other values are refused |
| `SIM_ASSETS_CDN_ORIGIN` | `https://cdn.soul.game` | CDN origin compiled into the build |
| `VITE_EDEN_EXPERIENCE_WORLD_IDS` | the qualified Eden world id | Worlds that get the Eden experience; empty disables the check |
| `SIM_GOATCOUNTER` | site default | Visitor counter code or URL; `off` disables ([analytics](../operations/analytics.md)) |
| `SIM_GOD_UPLOADS_CDN` | `1` | Route god uploads through the CDN Worker |
| `SIM_PREBUILT_WEB_ROOT` | unset | Use web builds made elsewhere (below) |
| `MARS_WEB_SRC` | `.lane/mars-web` | Mars web asset overlay |

**Prebuilt web.** With `SIM_PREBUILT_WEB_ROOT` set to a directory holding `<build>/dist` and `<build>/WEB-BUILD.json`
for both builds, release.sh installs those instead of running Vite (`prebuilt-web.mjs install`). The receipt must
match the full source SHA, build id, base path, CDN flag and origin and the Eden pin; every artifact hash is checked
before and after copying. `modal-web-build.py` produces such builds on Modal.

## Activation and handover

`activate.sh <stage> <release dir> [--restart|--reload]` runs on the host as root (release.sh calls it over SSH). It
moves the stage link `/srv/sim-worlds/<stage>` to the new release, keeping the old one as `<stage>.previous`, then
either reloads or restarts the unit:

- **Reload** (the running unit is the keeper and the release carries the same `keeper.mjs`, or `--reload`):
  `systemctl reload` sends SIGHUP and the keeper hands the worlds over to the new launcher without closing the port.
- **Restart** (first install, a changed `keeper.mjs` without `--reload`, or `--restart`): every world restarts.

The handover:

1. **prepare**: the running launcher finishes any world creation, holds new boots and registry writes, and lists its
   running worlds.
2. **start**: the new launcher starts and adopts those worlds; it proxies to them and boots nothing yet.
3. **switch**: new connections go to the new launcher. The old one answers what still reaches it with
   `Connection: close`, so each connection ends cleanly after its next response. The launcher keeps idle connections
   130 s, longer than the reverse proxy's idle timeout, so the proxy closes them, never the launcher mid-request.
4. **take over**: one world at a time, the old launcher stops the world (it saves a snapshot and exits), then the new
   launcher boots it on the same data. Requests and viewer sockets for that world wait; they do not fail. A world
   never has two writers.
   - **pre-warm**: before the stop, the new launcher starts the world's next process in standby (`SIM_STANDBY=1`,
     `apps/server/src/standby.ts`): it loads its code and waits for SIGUSR2 without opening its database or port. The
     pause is then the stop plus opening the data. A world is pre-warmed only when the unit's cgroup and the host both
     have room (768 MB by default, `SIM_PREWARM_NEED_MB`); otherwise it boots cold. `SIM_PREWARM=0` turns it off.
   - **canary**: the first world (not an old-world fork) moves first and must answer `/v1/config`. If it cannot,
     nothing else moves: the old launcher serves again, the new one exits and `keeper.json` says `rolled-back`.
     `SIM_HANDOVER_CANARY=0` turns it off.
5. **exit**: the old launcher finishes its last responses and exits.

After the handover activate.sh waits up to 60 s for `http://<loopback>:<port><base>/__sim/healthz` to report the new
build, then requires every world in `<data>/worlds.json` to answer `<base>/w/<slug>/v1/config` within 90 s. On a
canary roll-back it moves the link back and exits 1. On any other failure it moves the link back to
`<stage>.previous` and reloads (or restarts) again, which runs the same handover in reverse; a failed reverse reload
falls back to a restart. The keeper records its pid, sha, the active build and the last handover per world in
`<data>/keeper.json`.

**Reload with a changed keeper.** `--reload` hands over even when the release carries a new `keeper.mjs`: the
running keeper stays and runs the new launcher (no canary until the new keeper is installed). `keeper.json` then
still names the old keeper, so keep passing `--reload` until a planned `--restart` at a quiet time. A change to the
unit file or to `/etc/sim-worlds/<stage>.conf` (port, data, caps) also needs `--restart`.

**Restarts without refused connections.** The optional `deploy/sim-worlds@.socket` lets systemd hold the port, so
during a restart new connections wait in the socket backlog instead of being refused. Its header has the commands to
switch it on (one last restart).

**What a viewer sees.** The page and API never get a refused connection. Each world's viewer socket drops once while
that world moves and reconnects by itself; "Reconnecting…" appears only after 3 s (`apps/web/src/viewer-arrival.ts`).
The page tries again 50 to 150 ms after the 1001 close, and the launcher holds that upgrade until the new world
answers, so the pause is the world's boot: 3.6 to 5.1 s on 0.123, 4.17 and 4.18 (#1583). The release probe's bar is
6500 ms. Each drop carries both parts (`retryMs`, `heldMs`), and the probe's report keeps the probe machine's load.
The new process answers while it is still running the ticks owed for the pause: its god layer's first perception pass
runs in slices then, as on a running world. Run whole, it held `/healthz` and every welcome for about 0.9 s on Eden 2026
(#2501). Its places pass (the door-safety index, a new day's places) runs in slices then too; whole, it held the
viewer's upgrade about 0.3 s on Eden 2026 whenever it landed just after listen (R14). The standby also bakes the god
world's terrain tiles from its stored ground, which the boot's first reconcile otherwise bakes inside the pause
(about 0.23 s on Eden 2026). `tools/world-launcher/handover-reconnect.test.mjs` hands Eden 2026 over between two pools
and holds the bar. `node tools/world-launcher/deploy/reload-local.mjs` runs a whole reload on this machine (keeper,
launcher, an Eden 2026 world, the release probe in headless Chrome, one SIGHUP) and prints the probe's bar.
A page running the previous bundle reloads at once only if the protocol changed; otherwise it keeps running and never
reloads by itself (#2368); its next page load takes the new bundle (`useSouls.ts`).
A page on a new-engine world reads no welcome: it reloads when a stream generation's baseline names a format (its
field 1) its bundle does not list, showing "A new version of this world is out: reloading." first, at most once a
minute per format (`apps/web/src/v2-engine/stream-format.ts`). A release that raises the format ships the page that
reads it before the worlds that write it; one that only adds fields an older page ignores keeps the number.

## Rollback

- **Automatic:** activate.sh puts `<stage>.previous` back on a failed handover, health check or world boot.
- **By hand:** run the command ship.sh wrote to `ROLLBACK.txt`, which is of the form

  ```sh
  ssh "$SIM_DEPLOY_USER@$SIM_DEPLOY_HOST" bash <previous>/tools/world-launcher/deploy/activate.sh production <previous> --reload
  ```

  Do not move the stage link yourself first: activate.sh records `<stage>.previous` only when the link still points
  at the old release.
- A code rollback leaves `<data>/launcher-settings.json` (`--unload-still`) as it is: builds before 0.130 ignore it, and a
  later 0.130+ build obeys it. Change it with `install.sh unload-still production <0|1>` or the next release's `unload_still`.
- Rollback changes code only. World databases keep every accepted event; never restore an older database to make old
  code run. Restoring data is a separate, deliberate operation ([disaster recovery](../operations/disaster-recovery.md)).

## The release-probe world

The probe's god CLI edits go to a dedicated world: unlisted, flagged test, owned by an operator account, with no
Soul a person owns. Releases never edit a person's world, and preflight stops when `SHIP_PROBE_CLI` is missing. One-time
setup on the production host (`op.mjs` accepts only direct loopback requests; `<port>` and `<base>` are the
production stage's):

```sh
node tools/world-launcher/op.mjs create-world --port <port> --base /worlds --name "Release probe (scratch)" \
  --template hello-hamlet --owner <account id> --slug release-probe --unlisted
node tools/world-launcher/op.mjs set-test --port <port> --base /worlds --slug release-probe --test true
```

Then, in an empty folder on the machine that will run the release, register and pair a god for it. This uses the old
engine's god command and routes, which a world on the new engine does not serve ([retired](../architecture/godmode.md#the-old-path-retired)):

```sh
node tools/god-skill/eden-god.mjs register https://soul.game/w/release-probe/
node tools/god-skill/eden-god.mjs pair          # prints a pairing code and waits
# on the host:
node tools/world-launcher/op.mjs god-pending --port <port> --base /worlds --slug release-probe
node tools/world-launcher/op.mjs god-approve --port <port> --base /worlds --slug release-probe --code <code>
```

Keep that folder as a secret of the release environment and point `SHIP_PROBE_CLI` at it; never print its session
file. Operator Soul and god commands work only on loopback and on worlds flagged test (`apps/server/src/op-souls.ts`,
`tools/world-launcher/op-souls.mjs`); they approve only TEST names for a synthetic operator account, and `god-approve`
is refused while any live Soul in the world belongs to anyone else.

## Retention

Nothing is pruned automatically. `tools/world-launcher/deploy/retention.sh --host "$SIM_DEPLOY_USER@$SIM_DEPLOY_HOST"` lists what
keep-N would delete on the host: routine compact backups beyond the newest 10 per stage (other backup names are never
touched) and legacy releases beyond the newest 5, always keeping every release a link points at or a process uses.
Dry run is the default; `--apply` deletes and should be run only after reading the dry-run list. `--keep-backups` and
`--keep-releases` change the numbers (at least 3 and 2). Test: `tools/world-launcher/deploy/retention.test.sh`.

## Measuring a handover

`deploy/swap-probe.mjs --origin http://<loopback>:<port> --base /worlds --slugs a,b --out probe.json [--posts]` GETs the
homepage and each world every 100 ms, holds one viewer socket per world, and reports refused connections, 5xx, the
longest error run, the slowest request and each socket's downtime. `--posts` adds a POST per world, which catches a
connection closed under a request. Run it through a reverse proxy with production-like transport settings to see
what a visitor would.

## Root-only world deployments

[`ship.sh`](#shipsh) sets `SIM_WORLDS_BASE=/` for a root web build; run the launcher with `--base /`. Existing `/worlds`
releases remain supported. Follow [world URL migration](../operations/world-urls.md) to preserve world identities and paired
agents when changing public slugs.
