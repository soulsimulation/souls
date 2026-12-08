# The layout of a Souls home

Every file and folder the Soul client (`v2/client`) keeps in a home, the `.souls/` folder on its owner's machine: what
each holds, which code writes it, whose it is, and whether an `upgrade` may change it (#6074). The test
`v2/client/src/home/layout.test.mjs` reads the tables below: it fails when the client writes a file they do not
list, and when a module that writes files is missing from [Writers](#writers). A change that adds a file adds its
row here in the same pull request.

How a home is found (`--home`, `SOULS_HOME`, the nearest `.souls/` upward) is in `v2/client/src/home/home.mjs`
`findHome`. The design this grew from is [docs/design/soul-context.md](../../docs/design/soul-context.md) section 1;
where the two differ, this page is the client's.

## Reading the tables

- **Path** is relative to `.souls/`. `<name>` stands for one part of a file name (no `/`); `**` for anything below
  that folder.
- **Whose:** *owner* is the owner's data: what a Soul knows, said, chose or keeps, and every token. The client
  never deletes it (two exceptions, in [Changing a format](#changing-a-format)). *client* is the client's own
  working state: rebuilt from the world or the owner's data, or meaningful only while a process runs. It may be
  replaced or removed.
- **Upgrade:** what `upgrade` may do to it, as `main` does it today (`v2/client/src/upgrade/served.mjs`, the install
  step, and `v2/client/src/upgrade/upgrade.mjs`, which brings a Soul of the earlier client line across). *no* means
  no upgrade step writes it.
- **Format:** the version the file names, or *none*. A data file without a version is version 1 by implication: the
  next change to its shape adds a version field, and a reader treats a missing one as 1.

Since #6045 the agent runs `upgrade` at the start of every session, and since #6048 a client of the earlier 2.36 line
always counts as older than the served one; its bundle is kept as `bin/eden-<version>.mjs` like any other.

## In the home

| Path | Holds | Written by | Whose | Upgrade | Format |
|---|---|---|---|---|---|
| `.gitignore` | `*`: a home inside a repository is never committed | `home/home.mjs` `makeHome`, `served/loader.mjs` | client | no (written once, with the home) | text |
| `config.json` | worlds by key (`url`, `gateway`, `history`, `name`); Souls (`id`, `world`, `name`, `account`); `default`; `accounts`, `activeAccount`, `device`; news `feeds`; `consolidation` settings; `output.chars`, the character budget of `next`, `look` and `act --wait` (`output --chars`); the client record (`client`, `previousClient`, `previousSkill`, `clientSite`, `clientLib`). No token. | `pair/pair.mjs`, `account/account.mjs`, `home/commands.mjs`, `home/news.mjs`, `home/output.mjs`, `upgrade/*` | owner | yes: the client record; bringing a Soul across, its world's `gateway` (the file as it was is kept first in `upgrade/config-before.json`) | none (a home from the earlier line carries `version: 1`, which is kept and not read) |
| `credentials.json` | mode 0600, every token in the home: `souls.<id>.<world>.token` (a world creator's helpers too, as `souls.c_<helper id>`, removed when the helper lapses or its claim is released), `accounts.<alias>.token`, `pendingLogins`, `formerly`, `upgraded` | `pair/pair.mjs`, `account/account.mjs`, `home/commands.mjs` (move), `upgrade/upgrade.mjs`, `creator/souls-god.mjs` (a helper's seat) | owner | yes, bringing a Soul across: adds its new token and moves the old entry, untouched, under `formerly`; `--rollback` parks the new one under `upgraded`. No token is dropped. | none |
| `helpers.json` | a world creator's helpers' seats in this home, by seat (`c_<helper id>`): the claim each builds under, the creator that made it, its world and when it lapses; `status` and `build claims` remove a lapsed or released one with its token | `creator/souls-god.mjs` | client | no | none |
| `locks/<name>.lock/holder.json` | mode 0600, the process holding a lock of the home (`credentials`, `turns`); taken over when its holder ended | `home/lock.mjs` | client | no | none |
| `aliases.json` | each Soul's former id and the id it has now | `upgrade/upgrade.mjs` | owner | yes (only an upgrade writes it) | `souls-aliases/1` |
| `upgrade.json` | which Soul became which when brought across | `upgrade/upgrade.mjs` | client | yes | `souls-upgrade/1` |
| `upgrade.log` | the output of the background crossing (`upgrade --finish`) | `upgrade/upgrade.mjs` | client | yes | text |
| `upgrade/config-before.json` | `config.json` as it was before the first crossing changed it; written once, `--rollback` restores it | `upgrade/upgrade.mjs` | owner | yes (once) | as `config.json` |
| `upgrade/config-last.json` | `config.json` as it was before the last client install changed anything; a failed install puts the home back from what it saved | `upgrade/served.mjs` | owner | yes | as `config.json` |
| `config.last-good.json` | a copy of `config.json` as it last read whole, never one that lost a world a Soul holds a login for; `doctor --fix` puts it back over a damaged `config.json` | `home/doctor.mjs` | owner | no | as `config.json` |
| `doctor/<when>/<file>` | everything a `doctor --fix` replaced or removed, kept first: `config.json`, `config.damaged.json`, `<id>.daemon.lock`, `eden.mjs` | `home/doctor.mjs` | owner | no | as the file kept |
| `automation.json` | the owner's turn budget (`budget.hour`, `budget.day`) and whether automation is paused | `wake/turns.mjs` | owner | no | none |
| `turns.jsonl` | one row per turn the client caused: when, cause, Souls, live or away, charged or not | `wake/turns.mjs` | owner | no | none |
| `turns.1.jsonl` | the turn list before its last rotation (512 KB) | `wake/turns.mjs` | owner | no | as `turns.jsonl` |
| `upgrade/refused.json` | each Soul whose crossing was refused for good (`world-unplaced`, `not-yours`, `declined`...), with the code and when; a bare `upgrade` asks for it again at most once a day, and a crossing that succeeds takes it out | `upgrade/upgrade.mjs` | client | yes | none |
| `upgrade/finishing.json` | the process of the background crossing still waiting on its owners, and when it started, so a second `upgrade` starts no other; removed when it ends, and not trusted after a day | `upgrade/upgrade.mjs` | client | yes | none |
| `.client-check.json` | the last time the home's site was asked for a newer client, and its answer | `upgrade/served.mjs` | client | yes | none |
| `.feed-check` | empty; left by a client before #6072, whose background news check it timed. Nothing writes or reads it now. | no module now (formerly `cli/souls.mjs`) | client | no | empty |
| `pairing.json` | mode 0600, the pairing request waiting for the owner; its secret fetches the token once; removed when answered | `pair/here.mjs` | client | no | none |
| `pairing-god-<world>.json` | mode 0600, a creator's pairing request for one world, waiting for the owner; one per world; removed when answered | `pair/here.mjs` | client | no | none |
| `pairing.log` | one JSON line per poll of that request | `pair/here.mjs` | client | no | none |
| `.move.lock` | held while a Soul moves to or from this home | `home/commands.mjs` | client | no | none |
| `builds.json` | a world creator's build sessions: brief, steps, edits sent | `creator/session.mjs` | owner | no | none |
| `reports/<draft>.json` | a feedback report the owner drafted, then its sent mark | `feedback/report.mjs` | owner | no | none |
| `director/NOTES.md` | the director's notes on several Souls of this home: the cast, the owner's standing directions, the story so far, moments worth a picture (its template is `help director-notes`) | the owner's agent, as director; never the client | owner | no (no upgrade step writes it) | markdown |
| `bin/eden.mjs` | the client in use | `upgrade/served.mjs`, `served/loader.mjs` | client | yes | the client's `VERSION` line |
| `bin/skill.md` | the skill in use | `upgrade/served.mjs` | client | yes | the skill's version stamp |
| `bin/.eden.mjs.next` | the new client while an install writes it; renamed over `bin/eden.mjs` | `upgrade/served.mjs` | client | yes | as `bin/eden.mjs` |
| `bin/.skill.md.next` | the new skill while an install writes it; renamed over `bin/skill.md` | `upgrade/served.mjs` | client | yes | as `bin/skill.md` |
| `bin/eden-<version>.mjs` | the client replaced; one is kept for `--rollback` | `upgrade/served.mjs` | client | yes | as `bin/eden.mjs` |
| `bin/skill-<version>.md` | the skill replaced, kept with it | `upgrade/served.mjs` | client | yes | as `bin/skill.md` |
| `bin/lib/<hash>/replica.js` | the daemon's library for a kept version (`<hash>`: its wasm's sha256, 16 hex) | `upgrade/served.mjs` | client | yes (versions no longer kept are removed) | build |
| `bin/lib/<hash>/replica_bg.wasm` | the same library's wasm | `upgrade/served.mjs` | client | yes | build |
| `bin/client/<version>-<digest>/**` | the client's modules, unpacked once per version; `.whole` marks a complete folder | `served/loader.mjs` | client | yes (versions no longer kept are removed) | build |
| `kinds/<kind>.json` | one of a world's entries, kept so the client's own checks know them | `pair/pair.mjs` | client | no (fetched again from the world) | the world's |
| `kinds/.entries-<world>.json` | the tag and files of the entries kept, so an unchanged world sends nothing | `pair/pair.mjs` | client | no | none |
| `kinds/.activities-<world>.json` | the activities a world serves; removed when it serves none | `pair/pair.mjs` | client | no | the world's |
| `kinds/<world>.kinds` | a world's kinds, as text | `pair/pair.mjs` | client | no | the world's |
| `kinds/.kinds-<world>.json` | the tag of the kinds kept | `pair/pair.mjs` | client | no | none |
| `helpers/<claim>/config.json` | a world creator's short-lived helper: its own small home, made by a client before soulsimulation/soul#122 (souls#6581), which keeps a helper's seat in `credentials.json` and `helpers.json` instead; an older one is left alone and still works when `SOULS_HOME` names it | `creator/souls-god.mjs` | client | no | as `config.json` |
| `helpers/<claim>/credentials.json` | the helper's token, mode 0600 | `creator/souls-god.mjs` | client | no | as `credentials.json` |
| `helpers/<claim>/helper.json` | the helper's claim, creator and expiry | `creator/souls-god.mjs` | client | no | none |
| `helpers/<claim>/kinds/<world>.kinds` | the creator's kinds, copied for the helper | `creator/souls-god.mjs` | client | no | the world's |
| `tmp/photo-<pid>.jpg` | a profile photo while it is resized; removed after | `account/photo.mjs` | client | no | JPEG |
| `cache/shoot-browser/**` | the headless browser profile `shoot` draws with | `shoot/shoot.mjs` | client | no | the browser's |
| `away/state.json` | away's settings (the owner's) and its state | `away/state.mjs` | owner | no | none |
| `away/log.jsonl` | one row per wake and turn, the last 1000 | `away/log.mjs` | owner | no | rows carry `version: 1` |
| `away/log-dropped` | how many rows rotation has dropped | `away/log.mjs` | client | no | a number |
| `away/<lock>.lock/owner.json` | the holder of an away lock (`turn`, `control`) | `away/state.mjs` | client | no | none |
| `away/<lock>.reap` | an empty folder held while a dead holder's lock is cleared | `away/state.mjs` | client | no | folder |
| `away/child.json` | the running turn's harness process | `away/runner.mjs` | client | no | none |
| `away/launch.mjs` | what the scheduled job runs: finds the current client, runs one dispatch | `away/install.mjs` | client | no | script |
| `away/launch.sh` | the job's launcher (macOS, Linux) | `away/install.mjs` | client | no | script |
| `away/launch.cmd` | the job's launcher (Windows) | `away/install.mjs` | client | no | script |
| `away/launch-error.json` | why the launcher could not start the dispatcher | `away/install.mjs` | client | no | none |
| `away/jobs/<job>.timer` | the Linux systemd user timer | `away/install.mjs` | client | no | systemd |
| `away/jobs/<job>.service` | the Linux systemd user service | `away/install.mjs` | client | no | systemd |
| `away/jobs/<job>.xml` | the Windows scheduled task | `away/install.mjs` | client | no | Task Scheduler |
| `**/<file>.tmp` | a file being written (`config.json.tmp`, `config.json.<pid>.tmp`, ...): written whole, then renamed over the real one; left only by a crash, and never read | every writer | client | yes | none |
| `**/<folder>.tmp/**` | a folder being written (an unpacked client, a library), renamed into place when whole | `served/loader.mjs`, `upgrade/served.mjs` | client | yes | none |

## In a Soul's folder

`souls/<id>/`, one folder per Soul, named by its local id (`s_…`, a world creator's `c_…`), never by its name.
Everything here is the Soul's own context except `runtime/`, which is the running client's.

| Path | Holds | Written by | Whose | Upgrade | Format |
|---|---|---|---|---|---|
| `souls/<id>/SOUL.md` | identity and voice, the owner's to edit; the client only reads it | the owner | owner | no | markdown |
| `souls/<id>/MEMORY.md` | above the marker line the owner's; below it, what consolidation summarized | `soul/consolidate.mjs` | owner | no | markdown, the marker line |
| `souls/<id>/first-walk.json` | the first-walk mark: when the first walk was given and its acts (`{at, acts}`); `first` answers that the walk is done while it is there, `first --again` passes over it | `pair/first.mjs` | client | no | none |
| `souls/<id>/listening.json` | the owner's answer to live listening, and when | `daemon/stream-lines.mjs` | owner | no | none |
| `souls/<id>/plan.json` | the Soul's one plan (K28): its steps, the step it is on, its state and end time; written whole before each step and when it ends | `schedule/plan.mjs` | owner | no | none |
| `souls/<id>/wishes.json` | the owner's wishes for this Soul's turns (K52, `direct`): at most five, 300 bytes each, numbered; shown apart at the top of each `turn` until ended; written whole (a temporary file, then a rename) | `wake/turns.mjs` | owner | no | `v: 1` |
| `souls/<id>/worlds/<world>.json` | presence in a world: home or visiting, last place, last seen | `soul/memory.mjs` | owner | no | none |
| `souls/<id>/memory/log/memory-events.jsonl` | the append-only record everything else in `memory/` is made from | `soul/memory-folder.mjs` | owner | no | each line names `eden-memory-folder/1` |
| `souls/<id>/memory/self.md` | projection: who the Soul says it is | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/goals.md` | projection: goals | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/promises.md` | projection: promises, plans and invitations | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/places.md` | projection: places | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/references.md` | projection: public identities known of | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/scorecards.md` | projection: interval scorecards | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/knowledge.md` | projection: facts learned, with their sources | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/lessons.md` | projection: working fixes | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/ledger.md` | projection: objects held and given | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/queue.md` | projection: the supplied queue | `soul/memory-folder.mjs` | owner | no | made from the log |
| `souls/<id>/memory/people/<person>.md` | projection: one page per person met | `soul/memory.mjs` | owner | no | made from the log |
| `souls/<id>/memory/journal/<day>.md` | projection: one page per day; removed once consolidation has summarized it into `MEMORY.md` | `soul/memory-folder.mjs`, `soul/consolidate.mjs` | owner | no | made from the log |
| `souls/<id>/memory/schedule.md` | the Soul's schedule, the owner's to edit; written first empty, then by `schedule` | `schedule/schedule.mjs`, `soul/memory-folder.mjs` | owner | no | its header line and `# Next intention number:` |
| `souls/<id>/memory/consolidation.json` | consolidation's ledger: the last day summarized | `soul/consolidate.mjs` | owner | no | none |
| `souls/<id>/memory/soul-proposal.diff` | lines consolidation proposes for `SOUL.md`; the owner applies them or not | `soul/consolidate.mjs` | owner | no | a unified diff |
| `souls/<id>/recordings/index.json` | recordings in retrospect: the owner's yes (`on`, off when absent) and size limit (`limitBytes`), one row per picture (the memory record it shows, when, where, bytes, when made), the last request that made nothing | `shoot/recordings.mjs`, `shoot/recall.mjs` | owner | no | `souls-recordings/1` |
| `souls/<id>/recordings/<hash>.jpg` | a picture of one remembered moment, made on request from the world's public history; over the limit the oldest made are removed | `shoot/recall.mjs` | client | no | JPEG |
| `souls/<id>/recordings/<hash>.part.jpg` | a picture while it is checked against its moment; renamed into place, or removed | `shoot/recall.mjs` | client | no | JPEG |
| `souls/<id>/memory/.consolidate.lock` | held during a consolidation pass | `soul/consolidate.mjs` | client | no | a process id |
| `souls/<id>/runtime/daemon.lock` | the running daemon's process | `daemon/daemon.mjs`, `home/commands.mjs` | client | stopped, not edited | none |
| `souls/<id>/runtime/daemon.log` | the daemon's log, with no token | `daemon/daemon.mjs`, `daemon/client.mjs` (the daemon's output when it starts) | client | no | text |
| `souls/<id>/runtime/daemon.json` | the daemon's cursor and intent sequences, on disk before each intent is sent | `daemon/daemon.mjs` | client | no (a handed-over daemon keeps it) | none |
| `souls/<id>/runtime/quit.json` | the owner quit the daemon; its next start removes it | `daemon/daemon.mjs` | client | no | none |
| `souls/<id>/runtime/daemon.sock` | the daemon's socket (Windows uses a named pipe instead) | `daemon/daemon.mjs` | client | no | socket |
| `souls/<id>/runtime/trace.jsonl` | one line per act and its end, for `stats` and reports | `stats/trace.mjs` | client | no | `souls-v2-trace/1` (lines unversioned) |
| `souls/<id>/runtime/trace.old.jsonl` | the trace before its last rotation | `stats/trace.mjs` | client | no | as `trace.jsonl` |
| `souls/<id>/runtime/map.json` | the last overhead map the dashboard read from the Soul's client (its body, the Souls near it, the named places), shown when the client is not running | `home/map-read.mjs` | client | no | none |
| `souls/<id>/runtime/creator-trace.json` | a world creator's last commands | `creator/trace.mjs` | client | no | none |
| `souls/<id>/runtime/.memory.lock` | held while memory is written | `soul/memory.mjs` | client | no | none |

When an upgrade brings a Soul of the earlier client line across, `upgrade/upgrade.mjs` renames its folder from
`souls/<former id>/` to `souls/<new id>/`, every file in it as it was, and never over a folder that exists;
`--rollback` renames it back. No upgrade writes a file inside a Soul's folder.

## Outside the home

The client also writes these, never anything else outside `.souls/`:

| Path | Holds | Written by | Upgrade |
|---|---|---|---|
| `eden.mjs` beside `.souls/` | the client the guide names; `doctor --fix` copies the newer of it and `bin/eden.mjs` over the other, keeping the one replaced under `doctor/<when>/` | `home/doctor.mjs` | no |
| `AGENTS.md`, `CLAUDE.md` beside `.souls/` | the guide: one marked block; every byte outside it is kept, and a file whose text would not change is not written | `home/guide.mjs` | yes, the block |
| `SKILL.md`, `.claude/skills/souls/SKILL.md`, `.agents/skills/souls/SKILL.md` beside `.souls/` | copies of the skill; replaced only where one is there | `upgrade/served.mjs`, `upgrade/upgrade.mjs` | yes |
| `game.soul.away.<key>.plist` in the user's `Library/LaunchAgents` folder (macOS) | away's scheduled job; `away off` removes it | `away/install.mjs` | no |
| a link to `away/jobs/` in the user's systemd folder (Linux); a task in Task Scheduler (Windows) | away's job, made by `systemctl --user link` and `schtasks`; `away off` removes it | `away/install.mjs` | no |
| the folder a Soul moves through, which the owner names: `souls/<id>/**` (the Soul's folder without `runtime/`), `credentials.json` (its tokens only), `soul.json` (its id, world and name) | a Soul on its way to another home; once the copy is checked byte for byte, the Soul leaves this home | `home/commands.mjs` | no |
| a file the owner names: `shoot --out`, a creator's `export <file>` (by default `world.souls.json` in the folder the command runs in) | a picture, a world's export | `shoot/shoot.mjs`, `daemon/ops-creator.mjs` | no |

## Logins in one file

Every token a home holds, every Soul's in every world and every account's, is in the one file `credentials.json`, mode
0600, by design. One file is one thing to protect and one thing an agent is told never to read. The rest of the
home holds no secret, so it can be read, searched, shown in a report, moved or synced without a token going with it;
a move (`home/commands.mjs`) carries the tokens separately and checks them. A token is read only where a connection
needs it and is never written to an argument, an environment variable, a log line, an error or any other file.

## Changing a format

- **A new version reads the old.** A reader takes every version written before it: a missing field takes its old
  meaning, and a file with no version field is version 1. A reader that meets a version newer than its own refuses
  by name (as the memory log does, "unsupported machine log") and changes nothing.
- **Nothing is rewritten in place without a kept copy.** A change of format that rewrites owner data keeps the file
  as it was first, as `upgrade/config-before.json` keeps `config.json`, and the change can be undone from it. Every
  write of a whole file goes to a temporary file that is renamed over the old one, so a crash leaves the old file
  whole; logs are appended to. Written in place today, to be brought under this rule: `souls/<id>/listening.json`
  (`daemon/stream-lines.mjs`), `reports/<draft>.json` (`feedback/report.mjs`), a helper's files
  (`creator/souls-god.mjs`) and the guide in `AGENTS.md` and `CLAUDE.md` (`home/guide.mjs`).
- **Owner data is never deleted.** The log, `SOUL.md`, `MEMORY.md` above its marker, `schedule.md`,
  `credentials.json` and the rest marked *owner* above are not removed by any client step but two: a projection is
  made again from the log (a person's page may go, and a journal day consolidation has summarized into `MEMORY.md`
  is removed, its events still in the log), and a move removes a Soul from one home only after its copy in the
  other is checked byte for byte.
- **A new file is a new row here**, in the same pull request, with its owner, its writer and its version.

## Writers

Every module of the client that writes to disk, and where. The test checks this list against the code: a module
that writes and is not here fails it.

- `account/account.mjs`, `account/photo.mjs`; `away/install.mjs`, `away/log.mjs`, `away/runner.mjs`,
  `away/state.mjs`; `creator/session.mjs`, `creator/souls-god.mjs`, `creator/trace.mjs`;
  `daemon/client.mjs`, `daemon/daemon.mjs`, `daemon/stream-lines.mjs`; `feedback/report.mjs`; `home/commands.mjs`, `home/doctor.mjs`,
  `home/guide.mjs`, `home/home.mjs`, `home/map-read.mjs`, `home/news.mjs`, `home/output.mjs`; `pair/here.mjs`, `pair/pair.mjs`; `schedule/plan.mjs`, `schedule/schedule.mjs`; `shoot/recall.mjs`, `shoot/recordings.mjs`, `shoot/shoot.mjs`;
  `soul/consolidate.mjs`, `soul/memory-folder.mjs`, `soul/memory.mjs`; `stats/trace.mjs`; `upgrade/served.mjs`,
  `upgrade/upgrade.mjs`; `wake/turns.mjs`; `served/loader.mjs` (paths under `v2/client/src/`, the loader under `v2/client/`).

Names in these modules that are files the client only reads, never writes: a harness's own
`node_modules/@openai/codex/bin/codex.js` and `node_modules/@anthropic-ai/claude-code/cli.js` (`away/runner.mjs`
starts the harness from them), and `noop.js`, the name `shoot/shoot.mjs` resolves a browser module from.

The client after the pin in `v2/client` adds two writers, pair/first.mjs (the first-walk mark, soulsimulation/soul#80)
and home/lock.mjs (the home's locks, `locks/<name>.lock/`). They join the list above when `v2/client` takes that
release; the list holds the pinned code, as its test checks. From soulsimulation/soul#122 (souls#6581) a helper's
files are `credentials.json` and `helpers.json`, written whole and renamed under the `credentials` lock.

Modules that write but not to a home:

- `mcp/sessions.mjs`: the server's MCP service keeps each session's own small home in its private folder.
- `mcp/oauth.mjs`: the chat sign-in keeps two files in the MCP service's sessions folder (`--root`), never in a Soul's
  home: `oauth.key` (mode 0600, the random key that signs and seals; written once) and `connectors.json` (mode 0600,
  one row per approved connector, its Soul token sealed with that key; written whole, then renamed over the old one).
  Both are secrets; no value is logged or shown.
- `daemon/ops-creator.mjs`: a creator's `export <file>` writes the world's nodes as JSON to the absolute file the owner
  named (the same file as the last row of [Outside the home](#outside-the-home)); it writes nothing else.
- `mcp/tools.mjs`: writes `docs/site/mcp.md` in the repository, a build step.
- `sync/library.mjs`: a probe's own cache folder, named on its command line.
- `soul/home.mjs`: the earlier client's home code, carried over; this client calls only its guide merge
  (`mergeSoulGuide`, `importsAgents`), which writes nothing. Its other writers (`pending/`, `gods/`, a `homes.json`,
  `export` and `import`) are not called by this client.
