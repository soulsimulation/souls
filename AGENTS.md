# AGENTS.md

Rules for anyone changing this repository, human or agent (Claude Code, Codex, Cursor, …). `CLAUDE.md` imports this
file. Keep it short: every rule here binds; detail lives in the linked docs.

## What this is

This repository is `soulsimulation/soulsimulation` (renamed from `soulsimulation/souls` on 13 Dec 2026; GitHub redirects the old name). The product keeps its name: Souls.

Souls, the engine and web app behind soul.game: persistent worlds, Souls driven by their owners' own agents at the
edge, and god mode for world creators. The engine is `v2/` (`worldd`, `gatewayd`, `directoryd`); the site is the
launcher (`tools/world-launcher`). `mars/` still holds the page's renderer (its invariants:
[mars/AGENTS.md](mars/AGENTS.md)); `apps/server` and `packages/engine-mars` are the old engine, leaving. **Code wins
over docs**; fix a doc you find wrong. Start at [docs/README.md](docs/README.md). Checkout placement and recovery:
[workspace relocation](docs/process/workspace-relocation.md).

## Where the project is

- **Pre-alpha, zero users.** Nothing here is in production use. Accounts, Souls and world histories are disposable:
  never write migration code for them; wipe and re-pair. A bug or a half-finished feature on the live site is
  acceptable. A delay is not. Speed comes first; safety is restored by fixing what breaks, the same day.
- **Scope: swap the engine, keep the product.** The work is a scalable engine and a fuller Soul Actions system
  (`v2/`), fed into the product that already exists. The web app (`apps/web`: renderer, camera, sound, music, home,
  sign-in, panels) stays and is fed from the new engine; it is never re-made. The new Soul client and the new
  creator client stay; their source is the `soulsimulation/soul` repository, and `v2/client` holds the pin of the
  release the worlds serve. Rebuild a working thing only when that makes it better or is needed to connect it,
  and say the cost first.
- **The plan, in order:** Horizon 1 (the core for the first ten users), then Horizon 2 (the long tail). The plan
  issue (#6385) and its lane trackers (#6386 to #6396) hold the lanes, the order and every task.
- **Parts:** engine, world model, Soul Actions, Soul gateway and Soul API, Soul client, creator client, public
  stream, scene renderer, camera, app shell, identity and directory, infrastructure. Every task names its part, its
  horizon and the release it is for.
- **Terms:** intent (what a Soul's controller asks), receipt (the world's record of one intent, through its
  phases), event and event log (what happened), kind (a sort of thing), Soul API, Soul gateway.

## Setup and everyday commands

- Node ≥ 22.18 runs TypeScript by type stripping: no `enum`, no parameter properties, no other non-erasable syntax.
  pnpm 10: `pnpm install --frozen-lockfile`, then `pnpm assets:pull` (media is not in git).
- Local world: `v2/tools/dev/run.sh --port <port> --dir .local/dev` (dev sign-in, no model; needs `caddy`).
  See [docs/development.md](docs/development.md).
- Before a PR: `pnpm typecheck` (or `tsc -p` for the packages you touched), `node --test` on the affected test files,
  and the walk and bundle checks below when your change can affect them. What to run when:
  [docs/testing.md](docs/testing.md).

## Minds, money and data

- Local and test minds are **fake** (`BRAIN_MODE=fake`; anything else means live). Never run a live model unless the
  task is testing the models.
- The model budget is at most $1 per world per rolling 24 h, default $0.50, reserved before each provider call. Never
  raise it in code or tests.
- New worlds need a verified human owner. One god per world.
- Tests never use production data, production databases or ports of running services. Use an isolated `DATA_DIR`
  under an ignored path (`.local/`).
- Never commit secrets, `.env`, `deploy.env`, databases, run outputs or media. Never bypass the secret scanner or
  commit hooks (`--no-verify`).
- Never publish device details (personal paths, usernames, hosts, private IPs, SSH targets, local URLs, resource ids)
  in GitHub text, commits, proof or media. Run `node tools/proof/publication.mjs` on outgoing text/JSON; it cannot
  read pixels, audio or media metadata, so inspect those yourself. [Publication privacy](docs/process/publication-privacy.md)

## Engine invariants

- The engine core is deterministic: fixed tick, no `Date.now` or `Math.random` (randomness comes from the world RNG),
  zod as its only dependency, named diagnostics. Kernel changes apply or are refused with a reason.
- Never bypass support, ownership or admission; never move through forbidden geometry, teleport or silently respawn.
  Renderers, pose adapters and cameras observe state and never own a second movement path.
- **Taking part is a fifth order.** A Soul that joins a started activity asks for that activity's moves until it
  leaves. Each move the world gives it names its join as the cause. Leave is always accepted. Joined construction
  may keep it pending until the next physically safe operation checkpoint through general activity/entry
  semantics, not until the whole building finishes or merely an animation ends while support still needs the
  member. A stalled operation needs tested safe recovery or abort. Specify the concrete boundary before code;
  this contract adds no policy field or API. Ordinary carry and unrelated activities and commands keep their
  existing leave semantics, including final-holder safe lowering and a visible reason if lowering is blocked.
  Never invent a remaining holder. See [V1](docs/architecture/group-builds-v1.md).
- **Joined-build V1:** [the approved scope](docs/architecture/group-builds-v1.md) requires actual-state progress,
  safe recoverable pauses and consistent restart of physical work. It narrows completion scenarios, not safety;
  the specification is acceptance, not evidence that a runner has landed or passed.
- A local failure never stops the clock, the UI or unrelated actors; invariant corruption stays visible and contained.
- Skipped, `FIXME` and `TODO` checks count as unproved. Golden baselines change only with proof of an intended change.
- **No mechanism for one family.** Engine code names no kind and no part's role; what a kind needs, its entry says.
  A mechanism only racks could use is sent back in review. CI fails on a kind name in engine source.
- **General names.** A new fact, field, record or refusal is named for what it is (assembly, place, join point, open
  joins, holder, contact), never bay, beam or joist. Old names change when their code is touched.
- **Drawing follows the world's contacts.** Where the world says a hand or foot touches, the page puts it there. Each
  new visible action publishes its contacts. A page-side offset is a listed stand-in and never contradicts a world fact.
- **Racks first, never racks only.** Each design names one assembly that is not a rack and checks its rule on it.
- **Agents build from facts.** Every step is a published fact with its command; one only a test driver knows is a defect.
- Contract: [docs/architecture/engine-contract.md](docs/architecture/engine-contract.md).

## Checks

- **One check before merging:** `ci` on the pull request: build, plus the tests for the area the change touches.
  Before pushing a `v2/` change, run `v2/tools/ci.sh quick`. `ci` runs again on the merge group, where it only
  compiles the combined code (job `group-check`); no test runs twice.
- **Required checks** (main's ruleset): `ci-ok`, `gitleaks`, `path-guard`, `scrub-guard`, `proof-ok` and `fragment`.
  `proof-ok` and `fragment` can only pass.
- **Style never blocks.** Formatting, lint, changelog and description problems are fixed automatically or left as
  advice. A green, working change is never held for them.
- **Objects are tested when they change.** A kind's case files run when that kind is added or edited, when the
  rules that read it change, and nightly. Keep case files to a small sample per kind.
- **The net is after merging.** The full battery (walk, bundle, conformance, full Eden) runs nightly on main. A red
  nightly run gets a fix the same day. A real browser looks at the real address after every deploy.
- **Flaky tests:** fix or delete within the day. Never raise a timeout to pass.
- **Baselines and conformance pins** change in the same pull request as the change that moves them, with one line
  saying why.

## God mode build safety and seats

- **BUILDSAFE:** god edits that would cut off or bury a Soul (stand where it stands, put it inside a building,
  change the seat, bed or thing it uses) are refused, not repaired (`v2/crates/sim/src/edit/safety/mod.rs`, checked
  by `v2/crates/gatewayd/tests/edit_buildsafe.rs`). The same-batch repair of ways an edit newly cuts off is old
  engine only. Never add a separate after-the-fact walk fix.
- **SEATDEF:** seat heights come from the kind's model geometry (`v2/crates/replica/src/moves.rs`). A changed
  definition is a new revision; old revisions keep their bytes (`v2/crates/replica/src/kinds/defined.rs`). A seat is
  refused only above the body's standing reach (`place-out-of-reach`, `v2/crates/sim/src/slots/mod.rs`); a place
  reached by a line of holds (`holds_mm`, `v2/crates/sim/src/slots/holds.rs`) by its lowest hold's height; a place
  a hand puts at or takes from, only within an arm of the shoulder at one of its kind's stand points, at the place
  or at a grip of the thing put or taken (`v2/crates/sim/src/slots/hand_places.rs`).

## Scaling

- Work whose point is that Souls carries more Souls, agents, viewers or worlds starts from
  [docs/architecture/scaling.md](docs/architecture/scaling.md): the goal, and the rules that bind it. Never meet a
  number with a cap, a queue or a redirect. Keep one concern to one thread or process with its own limit and gauge.
  Measure in even and uneven load, and state the expected and the measured effect.

## Playtests and the swarm director

- Batteries, personas and casts live in `tools/playtest/`. Measure on a quiet machine only, two repeats per arm.
  Seats use one relative command per call. [docs/testing/playtests.md](docs/testing/playtests.md)
- Directed live casts: `node tools/playtest/playtest.mjs direct <cast>`, or the `souls-director` skill from a chat
  session. [docs/testing/swarm-director.md](docs/testing/swarm-director.md)

## How work is done

- **A task is one issue:** what is wrong or wanted, what is decided, how we will know it is done, its part, its
  horizon and release, and a ceiling in agent-hours. One lane works one task, does what it asks and stops. The ceiling is the
  hour at which the task stops and reports on its issue, finished or not; the work usually takes about half.
- **Stay in scope.** A small defect found on the way (about 30 minutes) is fixed in the same pull request. Anything
  larger is a new task. Widening scope or rebuilding a working thing needs the coordinator's yes, with the cost
  stated.
- **One branch `agent/<issue>-<slug>` and one worktree per task.** Small pull requests. Unfinished work sits behind
  a flag. No status, brief or report files in the tree.
- **A pull request says:** the issue, one line on what changed, and how it was checked. Add one short clip, taken
  on the old page, only when a viewer would see the change.
- **Merging:** when `ci` is green and the change does what the task asked, the coordinator adds `merge:ready`; the
  merge train (`merge-train.yml`) puts it in main's merge queue, which lands it. Engine-core changes, and a task that
  asks for a second read, get one independent read first. Nothing else needs a tier or a sign-off.
- **A task ends at merge.** What needs the real address, a signed-in seat or a release is a box on its release
  train's proof issue. The capability is done when the coordinator has ticked that box, with evidence that it was
  seen working on the real address with real input.
- Never commit secrets or bypass the secret scanner. Never publish device details (see above).
- Repo skills in `.claude/skills/`: `first-day`, `e2e`, `souls-director`, `entry`, `activity`, `coordinator-handoff`. Agent definitions in
  `.claude/agents/`: `coordinator`, `lane`, `reviewer`.

## Development coordinator

- **The plan lives in two places.** The plan issue (#6385) and its lane trackers (#6386 to #6396) list the lanes,
  the order across them and every task. The master view is Gene's page: his inbox, the blueprint, and the state of
  every part and lane. Keep both true.
- **Talk to Gene through the master view's inbox.** A decision or an action he must take is one inbox item with
  the choice stated, a recommendation and what happens if he says nothing. Read his answers and notes there at the
  start of every wave. Do not ask what is already decided. Decide engineering questions yourself, low and
  medium-level ones alike, and say what you decided in the daily update.
- **Stay thin:** dispatch one task per lane, read each result against its task, merge, release. Do not do a lane's
  work. Keep at least six lanes running, more as far as processor, memory, `ci` and testing allow. The usage quota
  is not a reason to slow down, and a blocked lane is not a reason to stop: another lane is not blocked.
- **After each wave:** update the tasks, lanes, parts and releases on the master view, and leave one short update
  in the inbox. No separate checkpoint documents.
- **Gene alone decides** high-level priorities and wishes, spend, anything on production, and what only he can do
  (accounts, sign-ins, DNS, mail, payments). [Coordinator contract](docs/process/development-coordinator.md)

## Release and operations

- A release is main at the moment it is cut. A real release run on a nightly that is not green or is over 36 hours
  old asks for its input `nightly_red_reason`: give the reason in one line and go on. It is built by the release run
  (the engine in `release-v2.yml`'s job `release`, the page in `release.yml`'s job `ship`), deployed, then looked at in a real
  browser on the real address: the world draws, a Soul moves, sign-in works, the home page is intact. If not, switch
  back and fix.
- **First day comes first.** A release is not done until the `first-day` skill passes on the real address: a fresh
  agent that knows nothing of this repository takes a new person from New Soul to a named Soul they can see and
  instruct, approved on the page. Judge by the screen, never by a client's or another agent's report.
- No freeze and no required gate receipt: a release pins a commit. How a release runs, job by job:
  [docs/release.md](docs/release.md).
- **When to release:** in the trains the plan (#6385) names, plus critical fixes: a core path broken live ships its
  proven fix at once. At most two releases a day. The release's own checks and the look on the real address are the
  gate; a broken release is switched back and fixed the same hour.
  [Release cadence](docs/process/development-coordinator.md#release-cadence)
- Never touch services, users, DNS or proxies on the host that aren't Soul's. [docs/operations.md](docs/operations.md)

## Visitor analytics

- `apps/web/src/visitor-counts.ts` is cookieless and never sends a query string, hash, Soul id or token. Automation
  is excluded (`navigator.webdriver`, `?shot`, `skipgc`). A CSP fetch directive must allow the counter origin.
  [docs/operations/analytics.md](docs/operations/analytics.md)
