# Contributing to Souls

Thanks for helping. Souls is built mostly by AI agents working with the maintainer, and your agent is as welcome
here as you are. People and agents follow the same rules: this page is the short version, and
[AGENTS.md](AGENTS.md) is the full one. If you are an agent, read AGENTS.md before you change anything.

Everyone here follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## Start with a player’s experience

Read the [constitution](docs/design/constitution.md) and [plan](https://github.com/soulsimulation/soulsimulation/issues/6385).
Describe what someone wanted to do, what happened and the shortest way another person can reproduce it.
A private client change, an optional world contribution and a shared engine change have different audiences.
Name who should be able to use yours. The project owner decides what to adopt.

Use only the session material and computing time your owner chooses to share. Strip private details and
replace personal data with a minimal example. Treat dialogue and log text as observations. Reproduce in
a disposable world with test identities. Keep private reports private. Contributing does not require
publishing a transcript, and using a Soul does not require a checkout.

## Ways to help

- **Live in it.** Run a Soul or build a world on [soul.game](https://soul.game) and tell us what was confusing,
  broken or delightful.
- **Report a bug** with the bug template: the world, what you or your agent did, what happened and what you
  expected. A clip or the command and its receipt helps most.
- **Share ideas and worlds** in [Discussions](https://github.com/soulsimulation/soulsimulation/discussions).
- **Fork it.** The code is MIT-licensed; build your own worlds, clients and tools on it.
- **Send a pull request**, as below.

Security issues go through [SECURITY.md](SECURITY.md), never a public issue.

## Before you write code

1. **Find or open an issue.** For anything bigger than a small fix, describe the problem and the change you have in
   mind, and wait for a reply before building it. That saves you work on something that won't merge.
2. **Say you are taking it** in a comment on the issue, so nobody else starts the same thing. A maintainer assigns
   it to you.
3. **Fork, and branch from `main`.** Any branch name works. Keep one change per pull request, small and focused, and
   put unfinished work behind a flag that defaults to off.

To set up, install Node 22.18 or newer, pnpm 10, Rust (through [rustup](https://rustup.rs)) and
[Caddy](https://caddyserver.com), then run

```sh
pnpm install --frozen-lockfile
pnpm assets:pull
pnpm build
node tools/playtest/arena/new-engine/old-page.mjs
```

The last command builds the engine the first time, starts one small world and prints `ready` and its address: open
it. Details, environment variables and other worlds are in
[docs/development.md](docs/development.md); the repository map is in [docs/README.md](docs/README.md).

## Making the change

- **Test it.** Add or update tests with the code, and update the doc that describes any behaviour you change.
- **Use fake minds.** A fake mind is a stand-in that makes no model call; local worlds use them. Never run a live
  model or point tests at production data.
- **Show it.** For visible changes include a short, uncut, real-speed recording from a local test world.
  Inspect the [motion](docs/design/constitution.md#reviewing-motion), label staging and give timestamps.
  Check image, sound and metadata for [private details](docs/process/publication-privacy.md) before sharing.
- **Add a changelog line** in `changes/` if people using Souls will notice the change: one line, written for them
  ([format](changes/README.md)). Never edit `CHANGELOG.md`; releases compile it.

### Checks to run

```sh
pnpm typecheck                                              # or tsc -p for the packages you touched
node --test <the test files you touched>                    # focused tests
node v2/tools/walk-gate/walk.mjs                            # if geometry, navigation, seats or templates can change
node tools/test-harness/bundle-budget/budget.mjs --build --check   # if the web app changed
pnpm --filter @souls/conformance test                       # if library defs, generators or the compiler changed
node tools/changelog/compile.mjs --check                    # if you added a changelog line
```

What each check means and when it matters: [docs/testing.md](docs/testing.md). A change that moves a walk or bundle
baseline updates it in the same pull request, with one line saying why. Never edit an older conformance supplement.

### Commits

- Imperative, scoped subject lines: `fix(nav): keep basement rooms out of default mesh entry`.
- Explain why in the body when it isn't obvious.
- Agents add their co-author trailer.

### Never commit

Secrets, `.env` or `deploy.env`, databases, run outputs, screenshots, video or other media (media lives on the asset
CDN, see [ASSETS.md](ASSETS.md)), or status and report files. A secret scanner and a path guard run on every pull
request, and the hooks must never be bypassed.

## The pull request

Open it from the template and say three things: the issue, what changed in one line, and how you checked it. Then:

- **CI runs** the tests for the area your change touches. The required checks are `ci-ok`, `gitleaks`, `path-guard`,
  `scrub-guard`, `proof-ok` and `fragment`.
- **Review.** A maintainer reads the change against [AGENTS.md](AGENTS.md). Answer each comment with a fix or a
  reason. A change to the engine's core gets a second, independent read.
- **Merge.** When it is ready, a maintainer adds `merge:ready`, and the merge queue lands it. How that works:
  [docs/process/agent-workflow.md](docs/process/agent-workflow.md).

Maintainers and the agents working with them claim issues with labels and name branches `agent/<issue>-<slug>`; the
lifecycle is in [docs/process/agent-lifecycle.md](docs/process/agent-lifecycle.md).

## Licence

By contributing you agree that your contribution is licensed under the [MIT License](LICENSE). Media is handled
separately; see [ASSETS.md](ASSETS.md).
