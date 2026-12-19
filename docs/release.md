# Releasing Soul

A release takes one commit on main to soul.game: the engine (`v2/`: the worlds' `worldd`, `gatewayd`, `directoryd`
and the viewers' origin) and the page with its launcher (`tools/world-launcher`). One dispatch of `release.yml` does
both; it calls `release-v2.yml` for the engine. This page is the path that run takes, in the order its jobs run. The
text it replaced, with the old server's steps in full (`release.sh`, the handover, the gate receipt, the freeze):
[release until 0.157](history/release-until-0.157.md). The engine's own steps and the checks a release head must
pass: [v2/docs/release.md](../v2/docs/release.md). How the version lines relate: [versioning](process/versioning.md).

## Release owner

The development coordinator is the release owner. Each release requires direct maintainer approval
in the active session. The coordinator dispatches the approved release, reads
its summary, rolls back on failure and makes the [post-checks](#post-checks). Production deletes still need the
maintainer's explicit yes. If a permission classifier refuses a step, the coordinator reports the exact step, the
workaround it tried and the exact command for the maintainer to run; it never hands back silently. One owner holds an
active release head; lanes and the repo steward don't deploy.

## When to release

Batch releases under [#6385](https://github.com/soulsimulation/soulsimulation/issues/6385).
An urgent core fix warrants a prompt release decision with proof. At most two releases a day. The release's
own checks and the look on the real address are the gate; a release that breaks a core path is switched back and
fixed the same hour. What a train must show on soul.game is the list of boxes on its proof issue. See
[release cadence](process/development-coordinator.md#release-cadence).

## Current production topology

The canonical site is `https://soul.game`, built and launched at base `/`; `souls.game` redirects to it. Internal
service and data names stay `sim-*`. Every listed world runs the engine's `worldd`, behind `gatewayd` and
`directoryd`; the launcher serves the page. There is one host and no second stage.

## The release head

- **A pinned commit.** The input `sha` pins the head: a full sha on main, newer than the last release tag
  (`tools/world-launcher/deploy/ship/release-pin.mjs check`). Every job uses it while main keeps merging. Without
  it a run takes main's HEAD.
- <a id="release-freeze"></a>**No freeze.** The repository variable `RELEASE_FREEZE` is read only when the input
  `sha` is empty (a run then refuses unless main's HEAD is the commit it names). Pin the sha instead.
- **No required gate receipt.** The input `gate` defaults to `report`: the job `receipts` is skipped and nothing
  waits for a Modal gate receipt. `gate=required` restores the old check ([accepted exceptions](#accepted-exceptions)).
- **The nightly.** A release is main at a green nightly (`ci.yml`'s daily full-scope run on main, 06:23 UTC), or its
  summary says why not. `release-v2.yml`'s preflight prints the last completed full run's result, commit and age (the
  daily one, or one by hand with no PR; scheduled runs that stood down for it are skipped and counted, #8017); a real run stops when it is not `success` or is over 36 hours old, unless `-f nightly_red_reason=<why>` is given, and
  that reason is then the first line of the summary (a dry run says what a real run would do and goes on; #6397).
- **The checks at the head.** `v2/tools/ops/release/release.sh checks` refuses a head where `ci-ok`, the seven v2
  CI legs, `scrub-guard` or `gitleaks` has not passed. The merge queue's green `ci` run at the head counts, so a
  merged fix needs no run of its own on main ([the list](../v2/docs/release.md#the-checks-a-release-head-must-pass)).
- **The client.** Worlds serve the `soulsimulation/soul` release that `v2/client/release.json` pins. To change it,
  tag the release in soul, then `node v2/client/pin.mjs pin <x.y.z>` and `node v2/client/pin.mjs check`, and merge
  the new pin; the next release bundles it ([the Soul client](../v2/client/README.md)). The old server's committed
  client is still checked at preflight (`release-client.mjs check`; `eden-sync.yml` stamps it on main when it changes).

## The release workflow

```sh
gh workflow run release.yml --ref main -f version=<v> -f sha=<full sha>                    # dry run: nothing goes live
gh workflow run release.yml --ref main -f version=<v> -f sha=<full sha> -f dry_run=false   # the release
```

Add `-f reseed=fresh` when the new build cannot read Eden's store. The inputs:

| Input | Default | Meaning |
|---|---|---|
| `version` | required | The release, such as `0.158`: the changelog section, the tag `v<version>` and the news entry |
| `sha` | main's HEAD | The pinned head (above) |
| `dry_run` | true | Build, stage and check against the live build; nothing moves or goes live, nothing is published |
| `date` | today (UTC) | The changelog date; give a real ship the date of its dry run of the same head, or stage refuses |
| `v2` | true | Also release the engine (the jobs `v2` and `v2-move`); `false` releases the page alone |
| `reseed` | none | `fresh`, or a label to resume: Eden's reseed on this build before the move (`rollback-v2.yml -f reseed=<label>` undoes it) |
| `eyes` | `gpu-runner` | Where the browser checks run: the `eyes` job on a `souls-timed` GPU runner, a GPU workstation (`laptop`), or the hosted runner (`runner`, no GPU) |
| `gate` | `report` | `required` makes a real ship need the receipts release (the old path) |
| `accept_host_codes`, `unload_still` | none | Passed to ship.sh (`--accept-host-codes`, such as `halted`; `--unload-still 0\|1`) |
| `receipts`, `accept_exceptions`, `receipts_only` | none, false, false | The gate-receipt path, used only with `gate=required` ([history](history/release-until-0.157.md#the-release-workflow)) |
| `feed_only` | false | Post the feed item of a release already live and tagged, and stop (the job `feed`) |
| `eyes_only` | false | Run the walks, poster, stall, header controls and the look against the live build, and stop |
| `look_origin` | `SIM_ORIGIN` | With `eyes_only`: the address [the look](#the-look) reads, signed out only |

`release-v2.yml` can also be dispatched alone, for the engine with no page release; it then makes its own tag,
GitHub Release and changelog (`-f target=production -f dry_run=false`; [v2/docs/release.md](../v2/docs/release.md)).

### The jobs, in the order they run

`release.yml` runs in the `release` concurrency group, one release at a time.

1. **preflight.** Main only; the inputs are sane; the tag `v<version>` does not exist; the pin or the freeze (above);
   `tools/changelog/compile.mjs --check`; the old client's stamp; with `v2`, the engine's checks at the head (main's
   copy of `v2/tools/ops/release/release.sh checks`), so a refusal stops both releases before anything moves.
2. **receipts.** Skipped in a dry run and at `gate=report`. It runs for `receipts_only` or a real ship under
   `gate=required`.
3. **v2.** `release-v2.yml` with `part=stage`. Its job `preflight` checks the head again; its job `release` builds
   `worldd`, `gatewayd`, `directoryd`, the ops tools, the templates tool and the page's WASM (`replica`), prepares the
   body assets, bundles them with the pinned client (`release.sh bundle`) and stages the bundle on the machine by hash.
4. **v2-move.** `release-v2.yml` with `part=move`: its job `release` again, without the build. Eden's reseed when asked
   (its pre-check alone in a dry run); the read-only plans (the front door, first in the summary, with any of its install's own checks that would refuse, run read only,
   as a warning; the owner's mailbox,
   the kept inbox, the Eden alias, each world's library entries); then, in a real release, the move by canary (one
   world, every other world, the gateway, the directory and the viewers' origin, the connector, last the front door:
   installed (`front_door=install`, release.yml's default since the owner's yes, #6004: checked through the front door,
   the file before put back on a failed check, `unchanged` with no reload when it is already the release's), or only
   compared with `front_door=compare`; a failure only a warning;
   [v2/docs/release.md](../v2/docs/release.md)); New world on this build (every template republished and dry-run forked,
   check only in a dry run); and the news entry once every world runs the build.
   Then its job **front-check** reads the site from outside ([`v2/tools/ops/front-check.mjs`](../v2/tools/ops/front-check.mjs),
   #6339): every listed world's agent paths (`proxy/front-paths.json`), every file `soulClient.files` names and the
   skill's version, a Soul's feedback and reports, the connector's card, and the rest of its points; its output is in
   the summary. A `PROBLEM` fails that job by name and nothing moves back: the worlds stay on the release and the
   release stays published. A world the front door has no line for, reached through the launcher's relay, passes with
   a line saying so. A dry run reads `agents`, `files` and `directory` only and never fails.
   What it found on 8 Dec 2026 (#7033), and why each is so:
   - `/v1/worlds` is the launcher's 404 `not-found` on purpose. The site has no public `/v1/worlds`: the page's world
     list is `/__sim/worlds.json`, which the launcher fills from the directory's list asked on loopback, and the
     directory's create (`POST /v1/worlds`) stays behind the launcher's own checks (`front-paths.json`). `list` and
     `headers` read `/__sim/worlds.json`.
   - The connector's card (`/.well-known/mcp/server.json`, 404 `mcp.not-here`), feedback and reports reached the
     launcher because the front door installed on the machine predated their lines. 0.158's install refused (Caddy's
     global options did not trust the CDN), 0.160's and 0.161's on a stopped world's gateway (#7433, #7448); 0.162's
     installed `soul-game-moved.caddy` (10 Dec 2026), and since then the directory and the connector answer them (#6004).
   - `POST https://souls.game/...` answered 404: souls.game reaches the machine, whose site for it redirected GET and
     HEAD only. The front door's install now also puts [`souls-game.caddy`](../v2/tools/ops/proxy/souls-game.caddy) in
     place (301 for GET and HEAD, 308 for every other method; #4972), so a release with `front_door=install` fixes it.
     The install refuses, changing nothing for souls.game, while another file Caddy imports has a site for the name,
     and names that file: the owner takes that site out, and the next such release installs it. Until then `domains`
     gives the warning `domains.not-ours` (souls.game's answers are not our file's), not a problem, so `ship` still
     runs; once our file answers, a wrong answer from it is a problem. The warning is retired when #4972 closes.
5. **ship** and **eyes**, side by side, once v2-move has passed, so the new page is walked against the origin, gateway
   and worlds it was built for. **ship** (the `production` environment) pulls media, builds the Mars web overlay and
   the changelog page with this release's section, writes the probe world's god folder, waits up to 20 minutes for
   the eyes' probe, then runs [ship.sh](#shipsh) with `--no-eyes` (and `--no-switch` in a dry run). After the
   activation and healthz the release is live; its `release` item, naming the client the worlds serve (#6352), goes
   to the site feed only once publish has tagged it (the job `feed`, #6353), and the feed serves no release item whose changelog entry the served page lacks.
   **eyes** (a `souls-timed` runner with a hardware GPU, never SwiftShader) runs `ship/eyes.mjs --gpu hardware`: the
   probe, walks, poster and stall. The two meet by commit status on the sha (`release/ship`, `release/eyes`);
   ship waits up to 45 minutes for the verdict and fails closed without a pass.
6. **eden-check**, **controls** and **look**, once ship has passed. eden-check reads `/w/eden/`: it answers and names
   the build it should. controls clicks every main header control on every moved world's page on the GPU runner, and
   fails on any console error or 4xx/5xx from the page's own origin. look is [the look](#the-look) at the real address.
7. **publish.** Real releases only, once ship, v2-move, eden-check, controls and look passed: compiles `changes/` into
   `CHANGELOG.md`, tags `v<version>` on the sha, creates the GitHub Release and opens the changelog commit as a pull
   request (`release/changelog-<version>`; the ruleset refuses a direct push to main).

The job `feed` runs after publish, and alone for `feed_only` (the retry). **Built by the release run:** the engine in `release-v2.yml`'s job
`release`, the page in `release.yml`'s job `ship` (`tools/world-launcher/deploy/release.sh`, inside ship.sh's stage).
A re-run of either builds again.

**A dry run** builds and stages both, runs the reseed's pre-check and the plans, stages the page with `--no-switch`
and walks the live page. It moves nothing, takes no backup and publishes nothing, so it never sees the
new page against the new origin; `tools/world-launcher/release-order.test.mjs` checks the order instead. Its browser
checks (probe, walks, poster, stall) measure the live build, and every verdict says so: "live <build>, not the
candidate <build>" (#7655), in the eyes log, `eyes-result.json`, the posted status and both jobs' summaries. A dry
run's failing check is evidence about the live build, never about the candidate.

**If ship stops after v2-move,** the engine stays moved under the page that stayed live; the summary says so, and
`rollback-v2.yml` takes it back.

## ship.sh

```sh
tools/world-launcher/deploy/ship.sh --label <version> --sha <full sha> [--dry-run | --no-switch] [--no-eyes] [--from <step>]
```

It ships the page and launcher: exactly the commit, from a clean tree, with no prompt. Its steps, in order:
**preflight** (local guards), **snapshot** (public healthz and read-only host metadata; writes `ROLLBACK.txt`),
**stage** (`release.sh production --no-activate`), **backup** (row-verified copies; not in a dry run), **probe-start**, **activate** (one `activate.sh --reload`; not in a dry run),
**probe-check**, **healthz**, **walks**, **poster**, **stall** and **cdn-walk**. With `--no-eyes` the probe, walks,
poster and stall are the eyes job's. Before the release is live any failure stops the run; after it, a failed check is
recorded and the rest still run. `ship-result.json` says `live`, `live-with-failures`, `stopped` or (no-switch)
`staged` (`staged-with-failures`). Options, environment and the activation's exit codes:
[history](history/release-until-0.157.md#shipsh). Tests: `node --test tools/world-launcher/ship-root.test.mjs`.

## The look

The release looks at the real address itself, after every deploy and in every dry run: the job `look`
([`tools/release/look.mjs`](../tools/release/look.mjs), #7383), in headless Chromium on a `souls-timed` runner's GPU (#7960: the hosted runner's software drawing spent most of its time to Live linking shaders). Its summary is
one table, a row per step with its seconds; a failed step fails the job by name, and publish waits for it.

- **Signed out:** the home page draws (its hero and the listed worlds), the world is up (#8040: its public stream's
  pointer, written by the world itself, reaches now; the look waits up to 180 s for it, its own row and seconds, so a
  look that starts while the release restarts the worlds does not spend the draw's time on the start), a world draws
  (`/w/eden/` says Live within 120 s and its stream advances), a Soul moves on it, and Sign in's first step answers (the provider's form opens). A world whose
  Souls all stand still makes "a Soul moves" `unproved`, not failed: the first day's walk is then the check.
- **Signed in, the scripted first day:** the marked test person is signed in with a one-time sign-in token from the
  provider (Clerk's `POST /v1/sign_in_tokens`; no password, no mail). A fake agent (the client the world serves,
  `BRAIN_MODE=fake`, no model) runs `pair`; the page's own Approve on the card approves it; the Soul is seen on the
  page; it is told to walk and the page sees it move; at the end it is retired as the page's Retire does, also when a
  step failed. It needs `CLERK_SECRET_KEY` (production environment secret) and `SIM_FIRST_DAY_USER` (the test person's
  provider user id, a variable); without them the first day is `not set up`, named in the table, and does not fail.
- **Issue checks, in the same sign-in** (#7741), each under its issue number in the table and on one line below the
  verdict: the Soul's look is set from words through the served client and the page draws it changed (#7548); the Soul
  climbs Eden's ladder and the page has it on the holds (#7454); a click on God in a world the test person owns is timed
  from the click to a usable panel, as `tools/god-skill/e2e/god-open-time.mjs` times it, against #7516's bar: the
  standing world `release-look` the test person keeps for it (`STANDING_WORLD` in `tools/release/made-worlds.mjs`, which
  no clean-up archives), never another of its worlds, and `unproved` when the test person does not own it (#8017). Each runs
  whatever the walk and the others gave (skipped only with no sign-in or no Soul in the world); a failed one is a
  warning and fails nothing: these are open issues' checks, not the release's. Together they add about 2 minutes to
  the look (at most about 8). #6535's kept words (a whisper to a stopped Soul, read in `pending` ten minutes later) is
  not one of them: its ten-minute wait and two more pairings would double the look for a check that is needed once.
- **A wrong address:** `gh workflow run release.yml --ref main -f version=<v> -f eyes_only=true -f
  look_origin=https://wrong.invalid` looks there, signed out only (a sign-in token is never sent anywhere but
  `SIM_ORIGIN`), and fails with each step named.

By hand: `node tools/release/look.mjs [--origin <url>] [--out <dir>] [--first-day ticket | --first-day
test-person:<name>]` (the first only where the key is, a job in the production environment; the second is a local
world's dev sign-in). The standing world of #8017 is made once by `gh workflow run first-day.yml --ref main -f
what=standing-world` (a production change: the coordinator's yes first).

## Post-checks

The naive-agent first day is the release's own now (#8027): a real ship runs `first-day.yml` after its look (job
`first-day`, which gates nothing), a fresh agent that knows nothing of this repository, which the look's fake agent is
not, with the test person signed in by the look's ticket. Its stills are the run's artifact and its verdict the run's
summary; look at the stills. `gh workflow run first-day.yml --ref main` runs it alone; `-f what=post-check` runs
[`tools/release/post-check.mjs`](../tools/release/post-check.mjs) (Eden, then a new world, made and archived), and
`-f what=approve -f names=<Name>,<Name>` approves those pending Soul cards for a run whose Souls are the test person's.
`-f what=retire-leftovers` retires every live Soul the test person owns, for good, through the page's own Retire
([`tools/release/retire-leftovers.mjs`](../tools/release/retire-leftovers.mjs)), and lists them: by hand only, when no
release, film or day run is using one. It then archives the check worlds (`first-day-*`, `walk-*`, `god-walk-*`,
`recovery-release-*`) the test person still holds, and asks again for each one named in `-f names=` (a world whose archive
is pending is off the account's list, and only a completed archive frees one of its five worlds); never `release-look`,
never a film's world. Each world and its answer are in the run's summary (#8195).
`-f what=film` and `-f what=rack-bay` run a shoot ([`tools/playtest/films`](../tools/playtest/films/README.md)) or the
rack-bay stage with the test person as the world's owner (#8029; worlds that stay: the coordinator's yes first).
No check signs in by hand or keeps a signed-in browser profile: the ticket's key never leaves GitHub. The naive agent
needs the repository secret `CLAUDE_CODE_OAUTH_TOKEN`; without it the walk says `not set up`. A check
leaves no world running that was not running before the release: every world holds about 1.9 GB from its start, even
empty, and on 28 Nov the five a post-check or a first-day run had made and only unlisted (walk-0148 to walk-0151,
fd-god-a) were 9.5 GB of the 19.9 GB the worlds held, until the memory limit ended a world every 35 s (#5492).

0. **Before the release**, the worlds running on the machine: `tools/release/running-worlds.mjs`, run there as root
   (`node - list` with this checkout's copy on its input), into `.local/release-<v>/worlds-before.json`.
1. **Eden:** `post-check.mjs eden` (`what: post-check`): the home page, Eden draws, stream requests 200, and no God
   Mode: the test person is not Eden's god, so the page offers none and the check records `godButton` and expects it
   false (#8206). God Mode is checked in a world the test person owns: step 2's new world and the release look's
   `release-look` (#8017).
2. **New world, God Mode for its maker:** `post-check.mjs newworld <out> walk-<run>` (`what: post-check`): made from the home page's New world (Eden village), it draws, its maker sees God Mode; then the check
   **archives the world it made**, also when a step failed, and passes only when the directory says `archived` and the
   world is off the account's list. The archive is the creator's own (`POST /v1/worlds/archive`, as God Mode's Forsake
   world sends it), carried out by the placement oneshot [`v2/tools/ops/archive-world.mjs`](../v2/tools/ops/archive-world.mjs):
   both units stopped, all data kept, restorable by an operator ([world archive](../v2/docs/runbook/world-archive.md)).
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

## A world for a live sitting

A live run on the real site whose world and Souls are the marked test person's (#6499): an unlisted Empty plain, one
creator, five Souls (a foreman and four builders). The test person's sign-in stays in GitHub (`first-day.yml`, modes
`stage-world`, `approve` with `pairs`, `stage-archive`; [`tools/release/stage-world.mjs`](../tools/release/stage-world.mjs));
the creator and the Souls run on the operator's machine. None of these drives a Soul or starts a build, and no step
calls a model. The setup as approved on #6392: one installation of the client the world serves; the creator in a home
of its own; one ordinary Soul home holding all five Souls; the approvals one at a time; four fresh agents, each bound
to one builder; the Foreman run by the operator, never by an agent.

Rehearse first, on this machine, with fake minds and nothing of the real site:
- the setup: `node tools/release/stage-world.rehearsal.mjs` (every step below but the sign-in, the real directory's
  list and archive, and the agents);
- the two plans, built by scripted participants who each send one `join`:
  `node tools/playtest/rack-bay/site.mjs local --list tools/playtest/rack-bay/fixtures/single-bay-east-final-sheet.json --plan mars:deck_single`
  (13 of 13 places, 24 joints), then `node tools/playtest/rack-bay/site.mjs list --plan mars:shade_site > .local/shade.json`
  and `node tools/playtest/rack-bay/site.mjs local --list .local/shade.json --plan mars:shade_site` (5 of 5, 6 joints).
  This rehearsal pairs each of its Souls in a home of its own; the shared home is the setup rehearsal's.

Who: **C** is the coordinator, who dispatches; **O** the operator, whose machine runs the clients. An approval run takes
about 2 minutes (one minute of it setup), making the world 2 to 5; with five approval runs the whole setup is about 25.
One run at a time holds the test person, and GitHub keeps only one more waiting: let each run end before the next
dispatch. Start only when `gh run list --workflow release.yml --status in_progress` is empty.

1. **O**, once, in a checkout: a key for this sitting. It prints the public half; the private half stays in the folder.
   `node tools/release/stage-world.mjs key --dir .local/sitting`
   And a name nobody would guess, for instance `echo "Sitting $(openssl rand -hex 5)"`: letters, digits, spaces and
   dashes, 40 at most. The address is made from it. Hand the name to **C** privately, as the codes below.
2. **C**: the world. The same name again keeps the same world.
   `gh workflow run first-day.yml --ref main -f what=stage-world -f world='<the name>' -f key=<the printed key>`
   The run fails while the world is on the public list: dispatch it again, the same.
3. **O**: the world's address and its creator's grant, sealed to that key in the run's artifact (`-1` is the run's
   attempt).
   `gh run download <run id> -n first-day-stage-world-<run id>-1 -D .local/sitting`
   `read -r W WORLD GRANT <<< "$(node tools/release/stage-world.mjs open --dir .local/sitting --file .local/sitting/keep/stage.json)"`
   `W` is its url, `WORLD` its address on the site: give **C** `WORLD`, privately.
4. **O**: one client and two homes, in a new folder outside any checkout: the creator's, and one for the five Souls.
   `curl -fsSO "${W}soul.mjs"; G="$PWD/creator/.souls" S="$PWD/souls/.souls"; mkdir -p "$G" "$S"`
5. **The approvals, five runs, one at a time.** Each approval must come within ten minutes of its request: **O** asks
   only when **C** is ready to dispatch, and asks for the next only when the one before is approved and started.
   - **O** asks for the creator and the Foreman; each prints a `code`.
     `SOULS_HOME=$G node soul.mjs god pair "$W" --creator "$GRANT"`
     `SOULS_HOME=$S node soul.mjs pair "$W" --name Foreman`
     **C**: `gh workflow run first-day.yml --ref main -f what=approve -f world=<WORLD> -f pairs='creator=<code>,Foreman=<code>'`
     **O**, when that run is green: `SOULS_HOME=$G node soul.mjs god start` and `SOULS_HOME=$S node soul.mjs start --soul Foreman`.
   - Then Ada, Bo, Cy and Di, each the same way. **O**: `SOULS_HOME=$S node soul.mjs pair "$W" --name Ada --another`;
     **C**: the same dispatch with `-f pairs='Ada=<code>'`; **O**, when it is green: `SOULS_HOME=$S node soul.mjs start --soul Ada`.
     Without `--another` the client asks for nothing (`soul-here`): the home already holds a Soul of this world. The
     same `pair` again answers `here` with the Soul it has: no second Soul is born.
   - One wrong card and nothing in that run is approved: the summary names it; ask again for that one and dispatch again.
6. **O** checks the five: `SOULS_HOME=$S node soul.mjs status --soul <Name>` for each gives five different `soul` ids and
   five different `body` ids. Every command in the shared home names its Soul (`--soul <Name>`): one that does not moves
   the home's default Soul (#8283).
7. **O** gives each builder to a fresh agent, one agent per builder: its own application home with nothing of the
   operator's settings and one allow rule, the client (`node <that folder>/soul.mjs`, as a test seat's, #8238); the
   Souls' home `SOULS_HOME=$S`; and its one Soul, named in every command (`--soul Ada`; `Ada next` to listen). A refusal
   by an agent's own safety check ends that seat, with nothing typed back. The Foreman and the creator are the
   operator's, never an agent's.
8. **O** waits until `SOULS_HOME=$G node soul.mjs god describe` lists the ground; before that, `place` is refused
   `scene.where`.
9. **O**, in the checkout, places one site at a time (#6499): site A first, site B only once pass 1 is over and its four
   builders have left, the shade after pass 2. Each prints the plan's id, the Foreman's point, the four stations and the
   one act that opens the build (`open`, for `act --request-json`).
   `SOULS_HOME=$G node tools/playtest/rack-bay/site.mjs place --god '["node","<that folder>/soul.mjs","god"]' --list tools/playtest/rack-bay/fixtures/single-bay-east-final-sheet.json --plan mars:deck_single --at 4,8.5`
   Site B: the same with `--at 4,48.5`. The shade: `node tools/playtest/rack-bay/site.mjs list --plan mars:shade_site > .local/sitting/shade.json`,
   then the same with `--list .local/sitting/shade.json --plan mars:shade_site --at -36,8.5`.
10. Afterwards **O** ends the clients (`SOULS_HOME=$G node soul.mjs god quit`; `SOULS_HOME=$S node soul.mjs quit --soul <Name>`
    for each of the five), then **C** retires the world's Souls, for good, and archives the world (all its data is kept):
    `gh workflow run first-day.yml --ref main -f what=stage-archive -f world=<WORLD>`
    About 2 to 6 minutes. `pending` in the summary: dispatch it again with `-f args=--pending` (the world is off the
    test person's list by then, and without it nothing is sent). **O** then deletes `.local/sitting` and the folder of
    step 4.

**What is public, what is not.** The run's log, summary and artifact are public. They show the
Souls' names and the answers. The world's name and address are kept out of all three, and masked: strangers who know an
unlisted world's address can walk their Souls into the set. (A new world is on the site's list for the few seconds
before it is taken off.) The creator's grant is an id that names its owner, not a key: pairing with it still needs
that owner's approval. Older public reports of the first-day walk hold the test person's; it is sealed here all the
same. A pairing code is a key while its request waits: whoever is signed in and holds a new Soul's code can approve that Soul as their own, and can decline any
request. The job reads the codes from its event file and masks them before any step could print them. Never re-run these modes with debug logging on: it prints
more than the masks were written for. Hand codes, name and address to **C** privately and never write them in an issue. A card that is not exactly what was named (a creator or a new Soul,
that name, that world, the test person's own grant) is refused, and then nothing in that run is approved; if an approval itself fails after that, the ones before it stay
approved and the summary names the rest. A request lives
seven days at the directory; the client gives it up after ten minutes.

## Rollback

Code rolls back; data never does.

- **The page and launcher:** `gh workflow run rollback.yml --ref main -f build=<we-previous> -f from=<we-live>
  [-f dry_run=true]`, the command a failed ship's summary prints. It refuses, changing nothing, unless the live build
  is `from` and `build` is the previous one ([history](history/release-until-0.157.md#rollback-without-ssh)).
- **The engine:** `gh workflow run rollback-v2.yml --ref main -f to=<good build> -f from=<live build> -f
  worlds="<world> ..." -f target=production`; a reseed's undo is `-f reseed=<label>`
  ([a rollback](../v2/docs/release.md#a-rollback)).

## Accepted exceptions

Only on the old path, with `gate=required`: a gate blocked only by blockers the maintainer accepted ships when the
receipts release also holds `accepted-exceptions.json` and the dispatch says `accept_exceptions=true`
(`root-release.mjs accepted`). The file's schema and the rules it is matched by:
[history](history/release-until-0.157.md#accepted-exceptions).

## Configuration

Configuration lives in GitHub, never in the repository; preflight names whatever is missing.

| Name | Kind | Purpose |
|---|---|---|
| `SIM_DEPLOY_HOST`, `SIM_DEPLOY_USER` | variables (or secrets) | SSH target of the production host, masked in every log |
| `DEPLOY_SSH_KEY`, `SIM_DEPLOY_KNOWN_HOSTS` | `production` environment secrets | SSH key and the host's known-hosts entry |
| `SIM_PROBE_GOD_JSON` | `production` environment secret | God folder of the release-probe world; ship and eyes refuse to run without it |
| `CLERK_SECRET_KEY` | `production` environment secret | Mints the look's one-time sign-in token for the test person; without it the scripted first day is `not set up` |
| `SIM_FIRST_DAY_USER` | `production` environment variable (or secret) | The marked test person's provider user id, for [the look](#the-look)'s first day |
| `SOUL_READ_TOKEN` | secret | Reads the pinned client's release while `soulsimulation/soul` is internal |
| `MERGE_TRAIN_TOKEN` | secret | Opens the changelog pull request so `ci` runs on it |
| `SIM_ORIGIN` | optional variable | Public origin, default `https://soul.game` |

Outside the workflow, the scripts read the same variables from the environment or an untracked `deploy.env`
(copy [`deploy.env.example`](../deploy.env.example)). The run's public artifacts hold only files that pass
`tools/proof/publication.mjs`; `ship.log` can name the host and never leaves the runner.
