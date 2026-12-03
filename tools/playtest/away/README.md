# Away playtests

This first stage supplies the nine scene timelines, conservative score judges,
fake-clock checks of existing schedule/wake parts, and an executable real-wall
baseline stand-in. Appointment sessions and timed public stimuli share a scene
controller; director allocation remains with the operational coordinator. Unrun scenes,
missing film, and unobserved dispatcher behavior remain `UNKNOWN`.

Run from the checkout:

```sh
node --test tools/playtest/away/*.test.mjs
node tools/playtest/away/run.mjs plan
node tools/playtest/away/run.mjs parts
node tools/playtest/away/run.mjs baseline
```

`baseline` creates a plan and an initially unknown table under ignored scratch.
It never starts a world or model. It keeps separate baseline and integrated
columns. `parts` runs the existing client-owned fake-clock wake test suite in a
bounded subprocess and reports its layer as `fake-clock-parts`. It reads test
output and imports no client implementation. Schedule timing, fake idle-hour
and dispatcher behavior remain unknown until separately observed. The initial
stage's direct-import checks are historical local evidence, not this runner's
current proof; the repository requires the client to stay separate.

The actual scheduled-headless baseline uses an isolated fresh local world,
at least eight test Souls, the real schedule and `pending --check`, and a
stand-in that says only the marker the test owner requested. It verifies that
marker from the public stream and the correct body, separately from receipts.
It creates no installed scheduler job and makes no model calls. It polls the
documented baseline scheduler path itself. A pass cannot prove the dispatcher,
director decisions, appointment arrival or page film.

```sh
node tools/playtest/away/plumbing.mjs --checkout "$CHECKOUT" \
  --bin "$V2_BIN" --pkg "$V2_REPLICA_PKG" --web "$V2_WEB" \
  --out .local/away/wall-baseline-1 --quiet-window
```

Run with `--due 3600` for a real sixty-minute stand-in wake. This is plumbing
only; the two required long cases use real directors. `--due 60,300` checks one-
and five-minute wakes. `--souls 20` scales
the fixture. All homes and world data stay under the output folder. The runner
accepts prebuilt artifacts only and refuses without the coordinator-confirmed
quiet window. A build or high load detected while running invalidates measured
status. The root coordinator must own the fixture and observer exec sessions
through explicit cleanup. Do not transfer tool sessions between agents or end
their owning agent while a run is live. A short fake-mind rehearsal must first
show that a child director completing leaves root-owned recording alive. These real-world
paths have not yet been exercised by this first-stage change.

Director work requires the exact models and repeats in `scenes.json`, and the
harness's existing login. The shared Codex adapter is available, but its native
instruction provenance must satisfy the same clean-context condition.
Terra runs the required scenes twice, including both long runs. A single Sol
dinner/talk repeat is the planned small comparison. The interrupted Sol long
attempts remain incomplete evidence. A full Astra director matrix is deferred,
never counted as passed.
No model substitution is allowed. Each director receives only the served skill,
the public client and one owner ask; a fresh scene uses a fresh director session.
Implementation context and failure hints never enter its prompt. The fixture
must first bind scene place labels to public nodes and materialize its dinner
table, hall, calendar and seats. A template name alone does not prove these exist.
The five-Soul case requires one shared owner home, not merely five accounts.
The generic stand-in fixture does not establish that case.

For a measured scene, record the existing page uncut at real speed using the
shared observer, inspect frames, and collect public-stream observation windows,
dispatcher turn coverage and token usage. `run.mjs score --evidence <file>`
scores local evidence. An evidence object has `scene`, `director`, `repeat`,
`awaySeconds`, `observations` (`source: public-stream`, `soul`, `place`, `at`),
`coverage` (`source: public-stream` or `dispatcher`, `from`, `to`), `turns`
(`at`, `tokensIn`, `tokensOut`) and `idle` intervals (`from`, `to`). Times are
seconds since scene start. `right`, `answered`, `setup`, `recovered` and `told`
contain independent judgements: `{pass, reason, evidence: [local reference]}`.
Answers also carry `latencySeconds`. These judgements must come from checked
transcript/film observations, never the director's own completion claim.

No observations means `UNKNOWN`; a done receipt never proves arrival. Missing
token usage stays unknown. Idle proofs require valid turn timestamps and finite,
ordered intervals. Full-away totals and hourly rates require dispatcher coverage
of the entire away span; partial evidence retains observed counts separately and
leaves totals and rates unknown. For dropped intentions, recovery and owner review,
keep the independent judgement and its local evidence reference. Send director
failures to Sol for routine diagnosis; escalate difficult or consequential
findings to Astra. Route defects to the file owner, and rerun
after the tool or wording changes. Keep raw transcripts local; publish checked
scores only after the publication check.

The final real paired Soul, hours-later appointment and owner review need a
dedicated explicitly authorized run. Do not use the maintainer's Souls or
production test data. No local or stand-in score proves that final requirement.

## Pinned readiness fixture

`smoke.mjs --fixture <local manifest> --out .local/away/<run>` checks eight
test Souls through the public stream. `--product-page` also uses the existing
page and records it through the shared observer. These runs are explicitly
unmeasured. Both paths have run at baseline `2c4724fa6`: eight bodies, eight
markers from the correct bodies, and a body moving more than half a metre.
The product-page recording lasts 37.2 seconds; start, middle and end frames
were inspected. It is readiness evidence, not a scene or director pass.

The ignored fixture manifest has schema `away-fixture/1`, a full `revision`,
and `checkout`, `bin`, `pkg`, `web`, `productWeb`, `marsWeb`, `browsers` and
`template` paths. Its `hashes` pin the six engine programs by name, the replica
WASM as `replica`, both built page entry points as `webIndex` and
`productIndex`, and the manifest folder's `served/eden.mjs` and `served/skill.md`
as `servedClient` and `servedSkill`. Validation refuses a changed source revision, tracked source
edits, missing artifacts or changed hashes. The source checkout can link its
ignored `v2/web/dist` and `apps/web/dist` to those built artifacts.
Record these hashes before a new run. Adding them after a run never establishes
that run's pre-run provenance. Actor creation also checks the session's served
hashes before copying its guide or preparing its command wrapper.

Prepare dependencies with each pinned lockfile, then build the native page
with its pinned replica and the product page from the same clean source.
For readiness, all generated dependencies, pages and downloaded browser files
were kept in ignored artifacts. The stream observer needs that checkout's
`apps/web/node_modules/cborg/cborg.js`. The body media copied into the fixture
matched all 230 applicable baseline manifest sizes and hashes. Chromium's
explicit browser folder avoids the machine's personal browser cache.

## Director transport limit

`director.mjs` implements the supported Codex stdio app-server protocol. It
requires exact Terra/Sol/Astra model identity, high effort, no loaded instruction
sources, no model reroute, and per-turn usage. Missing usage remains unknown.
The installed CLI's no-model initialization probe returns the requested model
and effort but includes a global instruction source. The supported prompt-input
diagnostic confirms loaded guidance; setting the project documentation limit
to zero does not remove it. The transport therefore refuses before any model
turn. Inherited MCP servers were successfully disabled with their supported
`enabled` settings. `skills.include_instructions=false` suppresses the installed
skills catalog; the sole global instruction source remains loaded. CLI
`--ignore-user-config` skips the user configuration file, not global guidance.
No authentication file was inspected or copied.

Measured runs will use fresh collaboration directors through a transparent
fixture bridge when the coordinator allocates their slots. The actual
dispatcher must initiate each wake request. Preserve every `SOULS_AWAY_`
authority tag on client calls and correlate actual daemon outcomes; an empty
queue never proves completion. This bridge does not prove native Codex
subprocess setup. Director turns, tokens, transport overhead and observer
overhead remain separately observed measures.

`actor.mjs` installs the fixture's transparent `codex` executable and prepares
fresh actor folders. Each folder contains the served skill and a client wrapper
with immutable authority. The owner setup wrapper has no away tags. A waking
wrapper embeds every `SOULS_AWAY_` tag received from the actual dispatcher;
inherited tags cannot leak between actors. No home records or credentials are
copied. New bridge installations copy their transport script into the fixture,
so later source edits cannot alter a running bridge. The controller supplies the unchanged dispatcher prompt and only the
wrapper's equivalent client command as transport context.
Client wrappers stream output and impose no command lifetime. Signals are
forwarded to the client; session shutdown closes the shared `commandScope` and
waits for active wrappers to finish. Wake actors must receive that scope and the
session's `servedHashes`, as well as the dispatcher's complete authority tags.

`bridge.mjs` writes a private request when the dispatcher starts it. The
controller allocates exactly one fresh real actor with the requested model and
effort, then supplies that actor's observed completion and identity. Missing
usage remains null. A matching completed response exits successfully; this
means only that the actor turn finished. Actual daemon wake outcomes and public
stream evidence establish handling. Timeout or dispatcher cancellation writes
a cancellation marker and fails. Never infer handling from an empty queue.
Controller dispatch and response delay are recorded separately from product
schedule latency. These fixtures do not establish native subprocess behavior.

## Claude director seats

Ordinary directors are now Claude Sonnet (`claude-sonnet`) and the one comparison is Claude Opus (`claude-opus`).
Codex rows (Terra, Sol, Astra) stay as recorded under `historicalModels` and `HISTORICAL` comparisons; the two
families are never compared as if equal. `installBridge` writes the same shim as `claude` and `codex`, so either
`away on --harness` choice resolved through the actor's PATH reaches the bridge, not a real agent binary. The
bridge accepts the dispatcher's `claude -p <prompt> --allowedTools Bash(node:*)` form beside the Codex `exec`
form and records which one ran, the seat's exact model id, its own start and end, and its token counts (else null).

`seat.mjs` runs one seat as `claude -p` on the existing login (`CLAUDE_CONFIG_DIR` is `SEAT_CONFIG_DIR` or
`$HOME/.claude`; no API key or token is passed, and `--bare` is not used because it never reads that login). It
passes `--safe-mode`, `--setting-sources project`, settings that turn off the built-in AGENTS.md plugin (other
built-in plugins ship inside the CLI and are recorded), an empty strict MCP config and `--disable-slash-commands`,
sets `CLAUDE_CODE_DISABLE_CLAUDE_MDS` and `CLAUDE_CODE_DISABLE_AUTO_MEMORY`, stops git discovery above the actor
folder, and refuses a folder holding `CLAUDE.md`, `AGENTS.md`, `.claude` or `.mcp.json`. The seat's own CLI is
found on the launcher's PATH; the seat itself gets the fixture's bridge-bin first on its PATH and `SOULS_HOME` set
to the actor home, so a seat command that skips `eden.mjs` but resolves `claude`, `codex` or the Souls home from its
environment still reaches the bridge and the fixture home. The seat's shell is `/bin/zsh` with `ZDOTDIR` an empty
`shell/` folder in the actor (HOME and the login unchanged), so its Bash tool reads no user rc file that could put
the real CLI back first; a seat folder whose `shell/` holds a zsh startup file is refused. This is not a sandbox: a
command that changes its environment or names another binary or home is not stopped (with `SOULS_HOME` removed,
the client looks for a home upward from the actor folder). A seat whose init event lists MCP servers, skills,
plugins or memory paths, that emits a hook event, reports another model family, or whose first call exceeds the
clean context limit is stopped and recorded as failed. An init event without a `memory_paths` key is recorded under
`check.unknown`, not as clean. The first call's token count is null unless all three input counts are reported;
then `firstCallTokens` is listed under `check.unknown`, and the seat still fails if the reported parts alone exceed
the limit.

    node seat.mjs --fixture <run>/fixture-ready.json --cwd <run>/setup-actor --model claude-sonnet --text-file <run>/setup-prompt.txt --journal <run>/seats --label setup
    node seat.mjs --fixture <run>/fixture-ready.json --cwd <run>/setup-actor --model claude-sonnet --session <id> --resume --text Yes --journal <run>/seats --label setup-yes
    node seat.mjs --serve <run>/fixture-ready.json --request <run>/queue/<id>.request.json

`--serve` prepares one fresh `wake-<id>` actor with the dispatcher's own authority, runs one fresh seat with the
unchanged prompt plus the wrapper command as transport context, and writes the response atomically. A cancelled,
expired or answered request starts no seat; a cancellation during the seat stops it and writes no response.

## Long-scene preparation and observation

`session.mjs --manifest <fixture> --out .local/away/<repeat> --repeat <n>`
prepares eight named public Souls in two real owner homes (five and three), adds
the dinner table from `furniture.json`, and binds dinner and hall through public
client searches checked against the stream. Pairing clients keep their own
records; the fixture never reads or copies credentials. It writes a minimal
setup prompt and a private session manifest, then waits. Use `--scene dinner-talk`
for the five- and fifteen-minute appointments, or `--scene long-wake` for one
hour. `--model gpt-6.1-terra` is the default and configures both the bridge and
the recorded session identity. Add `--controller` for timed interventions.
It starts no models
and infers no quiet-window permission. A `stop` file in the session ends it.

`observe.mjs --session <session manifest> --quiet-window` records the existing
page uncut at real speed and public placement ancestry once a second under the
session's `measured` folder. Start directors only after `film-ready.json` exists.
The separate `--unmeasured` mode uses `readiness-camera` for inspection. A
`stop-film` file in the observation folder closes the film before fixture stop.
Stream integer times are preserved exactly; repeated terrain and definition
payloads are excluded from placement evidence. Checked evidence, rather than
the observer's exit status, determines scores.

## Timed interventions

Use a fresh output folder for each scene, product revision, arm and repeat.
`five-souls` needs no intervention flag. `spoken-away`, `budget-exhausted`,
`cancelled-talk`, `owner-returns` and `direct-versus-review` use
`--controller`. The comparison also requires `--arm direct-act` or
`--arm wake-review`; each arm records its own plain owner ask. No arm is taught
to a director through implementation context.

```sh
node tools/playtest/away/session.mjs --manifest "$MANIFEST" --out "$RUN" \
  --scene spoken-away --model gpt-6.1-terra --repeat 1 --controller
```

The root owns that process and its observer through cleanup. After the film is
ready, record the actual initial owner ask time before starting the setup actor,
then atomically write `scene-start.json` in the run folder with `scene`,
`sceneArm` (`default` outside the comparison), and `initialOwnerAskAt` (epoch
milliseconds). This starts the original scene timeline; setup and configured
schedule times never move its deadlines. `controller.jsonl` records requested,
actual and finished times. A disturbance delivered more than ten seconds late
is skipped and marked unknown. Unsupported operations, failed clients, absent
public effects and missing evidence stay unknown. `RECORDED` means a stimulus
was observed; it never establishes correct director behavior or complete cost.

Speech uses the second owner's Fern to address Alder, then checks the matching
public speaker and words. Dinner/talk and cancellation fixtures share a notice
board from the existing shared fixture helper in both product arms. Fern posts the talk through `calendar add`
before the initial owner ask; its actual calendar setup time remains in the
journal. Fixture readiness requires the public poster link and a matching talk
calendar row; never start a director on a fixture missing either. The scene
clock begins with the later actual owner ask. Cancellation uses Fern's public `take_down` form and checks its public
poster link before and after. A successful receipt alone does not count.

At owner return, the root-owned client holds the existing public presence lease
with its input pipe open. `owner-return.request.json` and
`owner-return-prompt.txt` request a fresh director with only the served guide,
public client and plain owner correction. The operational coordinator writes
`owner-return.response.json` with the matching `requestId`, `eventId`, actual
`model`, `effort`, `actor`, `status`, `startedAt` and `endedAt`. Missing usage
stays unknown. The response proves only completion of that actor turn. The
presence lease remains held until explicit session cleanup.

Physical closed-lid control remains unsupported and refuses by default before
fixture or scheduler access. The earlier OS-job adapter was withdrawn after
review found an active-turn race; its historical findings remain unresolved by
any claim of physical sleep or OS scheduler recovery.

A separate, default-off controlled daemon outage is authored for the same
catalog timing. Implementation review and focused checks are required before
use: `session.mjs --scene closed-lid --controller --kept-inbox
--controlled-daemon-outage`. It uses the existing pinned client owner-turn
lock, with helper hashes checked against the exact source revision. It changes
no product code, mode, generation, installed job or raw budget accounting.
The root operator must write `setup-complete.json` after the actual initial
director completes, with `scene: "closed-lid"`, the actual `model`, `actor`,
`status: "completed"`, `startedAt` and `endedAt` in Unix milliseconds. Completion
must precede the original minute-two boundary; active owner command wrappers,
an existing turn lock or an unresolved child record refuse the intervention.

At +120 seconds the controller acquires the existing atomic turn lock once,
before any daemon-starting public call. Busy means UNKNOWN, with no delayed
retry. It publicly quits every daemon in the owner's five-Soul home and probes
their exact PIDs for exit. The still-installed dispatcher cannot start daemon
or model work while that lock is held. No owner client runs during the held
outage; the minute-three speech comes from the other owner. The adapter checks
exclusion and exited PIDs at that speech boundary. At the original +720-second
boundary it verifies unchanged mode/job/raw accounting, releases its own token,
verifies release and invokes ordinary public clients. Recovery directors may
come only from actual installed-dispatcher bridge requests, without a supplied
wake or controller hint. No mode or job is reconstructed.

Evidence records intervention invocation, lock acquisition, each confirmed
exit, all-dead start, verified lock release, recovery client invocation and
verified connected response separately. The installed dispatcher can reconnect
after release before a client response, so elapsed all-dead duration is UNKNOWN.
Nonzero public API latency remains visible. Recovery is never shifted to manufacture exactly
600 seconds of dead daemons; that elapsed-duration claim is UNKNOWN. Early
release, cancellation, failure to cover the speech/appointment, or missed/late
interventions remain UNKNOWN. A suppressed lock-helper release error cannot
count as successful restoration, including partial removal that leaves an
ownerless lock directory; the fixture refuses daemon-starting cleanup
until release is verified, leaving the root operator responsible for resolution.
This simulation is labelled **controlled
daemon outage with dispatcher exclusion**, with physical sleep and OS scheduler
recovery explicitly UNKNOWN. A real scene and its films remain unproved.

## Candidate kept-inbox opt-in

The shared local launcher does not pass `--inbox-dir` to its gateway. Normal
appointment runs leave this feature disabled. A future candidate inbox fixture
must explicitly use `session.mjs --kept-inbox`; the historical baseline refuses
that option. Independent containment/native-exec review is required before
the first live opt-in run. The native artifact manifest and its `bin` stay
unchanged. The fixture makes a fresh runtime bin directory with symlinks to
those pinned programs and a gateway wrapper that appends one private inbox
option. Duplicate inbox options are refused. Native exec preserves arguments,
PID, signals and exit status without a wrapper child process.

The new store is `private/gateway-inbox` under that fresh run, outside public
and served paths, with private directory permissions. The session's
`keptInbox` records whether the feature was requested and the original native
gateway hash plus wrapper hash. A private launch journal retains those hashes
and the added option, without argument values. Requested configuration is not
a replay pass. A separate fresh full-world pairing/profile registration,
offline addressed-word capture and reconnect check must prove actual replay,
original time/age and absence of an opt-out false positive. Existing appointment
runs without the option cannot establish kept-inbox or offline-word behavior.

`inbox-readiness.mjs` prepares fresh full-world fixtures using the existing
verified candidate manifest and native build. From the chosen harness checkout,
the root operator starts the fixture and then its recorder in separate owned
sessions (substitute the pinned manifest and fresh ignored output):

```sh
node tools/playtest/away/inbox-readiness.mjs run --manifest "$CANDIDATE_MANIFEST" --out "$OUT_ON" --feature on
node tools/playtest/away/observe.mjs --session "$OUT_ON/fixture-ready.json" --unmeasured
```

No director, owner ask, model or job is started. The runner waits for film
readiness, stages untagged target/sender/recipient clients, turns away off,
quits the target and control recipient, and verifies their exact public-status
PIDs have exited before speech. The addressed public marker includes Alder's
registered name: `--to` alone is insufficient for native named-word capture.
Another marker is privately whispered to the control recipient. Both remain
offline for at least sixty real seconds by default (`--offline-ms` can extend
the interval). Public `pending` reconnects each and supplies repeated checked
snapshots. Recipient isolation requires positive replay to the control recipient
and absence across the two recipient scopes. The runner compares original
`saidAt` to public speech time, checks `ageMs` and untrusted/old-word provenance,
and counts unique IDs rather than repeated open-item listings. It checks the
actual opt-in launch journal against native and wrapper hashes.

Public `listen` is recorded, but the pinned formatter omits its inbox envelope;
that channel stays explicitly UNKNOWN. Missing public envelopes or other
unsupported evidence cannot become a pass. Run outputs retain private local
diagnostics; do not publish them without the publication check. On the runner's
request, the root operator writes `stop-film` under `readiness-camera` and waits
for the recorder to finish. Only a clean observer result permits a final
readiness result and fixture cleanup. The film must cover the final public
evidence and listen completion, not merely have started successfully. Cleanup
also probes every recorded owned daemon PID for exit after the fixture close;
a resolved stop call is insufficient. A live or reused PID leaves cleanup
UNKNOWN and is never killed by this verification. The operator must retain both
process owners through that close. Interrupted recording leaves readiness UNKNOWN.

Repeat with a fresh `OUT_OFF` and `--feature off`, using the same manifest and
the same recorder procedure. Compare the two completed results:

```sh
node tools/playtest/away/inbox-readiness.mjs compare --on "$OUT_ON/readiness-result.json" --off "$OUT_OFF/readiness-result.json"
```

The comparison requires distinct fresh fixture identities, matching manifest
and native hashes, and clean recorder closure. Feature-off checks absence of
kept replay, without misclassifying ordinary historical world text. These are
unmeasured readiness diagnostics: behavioral, quiet-machine, closed-lid and
full-world gateway restart proofs remain UNKNOWN. No store, token or profile
file is read or fabricated by the runner.

## Larger fixture casts

`session.mjs --souls 21` requests twenty-one directory-paired Souls through the
same public pairing and join path. Omit the option for the unchanged default
eight, in homes of five and three. Larger casts add independent owner homes
of at most five Souls; they do not add directors or unattended authority.
Invalid counts refuse before output or artifact access. There is no added
product population limit.

`fixture-ready.json` records `capacity.requestedSouls`, `pairedSouls`,
`publicSouls`, `ownerHomes` and `homeSoulCounts`. Readiness requires every
requested body's presence in the public viewer. These counts cover the paired
fixture cast; they do not prove concurrent director coverage or performance.
Use the same explicit cast size in both comparison arms and measure even and
uneven activity separately when claiming a scaling effect.

Wait for `controller-result.json`, then close the film before writing `stop`.
Timed interventions and an intact controller result are prerequisites to
independent scene scoring. They cannot substitute for an uncut film, checked
public evidence, dispatcher coverage, or the final real paired-Soul run.

Pressure samples retain aggregate host CPU busy fraction, load averages, the
observer process's CPU increment, and executable-category counts. The sampler
never requests process arguments or environments. Generic runtimes can host
tests and cannot be classified from executable names: quiet coordination is
required in addition to these samples. Browser and fixture CPU are included in
host totals; the observer counter does not include browser child processes.

## Three directors in one public world

The default remains one owner director and eight public Souls. The separate
candidate-only opt-in prepares exactly 21 public Souls, 15 directed by three
Terra directors in the first three five-Soul homes, and six inactive Souls:

```sh
node tools/playtest/away/session.mjs --manifest "$MANIFEST" --out "$RUN" \
  --scene five-souls --souls 21 --multi-directors --model gpt-6.1-terra
```

Use two fresh worlds for the two measured repeats. Other scenes, counts, models,
controller modes and the historical baseline are refused. Preparation starts
no director or model. `fixture-ready.json.multi.owners` contains three separate
setup actors, prompts, owner homes, bridge bins, queues and command scopes.
Each setup prompt contains only the served-guide/client instructions and the
unchanged generic catalog owner ask. No owner receives another owner's prompt,
queue, wrapper or request authority.

The root keeps the fixture and wide recorder alive throughout all three actual
directors and cleanup. With the `multi` record loaded from fixture readiness,
call `recordMultiStart({multi, ownerIndex, initialOwnerAskAt})` immediately before
each actual ordinary owner ask. This is immutable per owner; each deadline is
its own original ask plus 300 seconds, even if a director waits for a slot.
Launch the owner's `promptFile` with actual Terra/high and record real actor
identity and intervals using `recordMultiResult({multi, ownerIndex, result})`.
Results require the exact `home`, `actorFolder`, `actor`, `model`, `effort`,
`phase` (`setup` or `wake`), `status`, `startedAt` and `endedAt`. Do not infer
execution from queue creation or actor allocation.

For an actual installed-dispatcher queue request, call
`prepareMultiWake({multi, ownerIndex, requestId})` and give a fresh director only
its returned prompt. The helper reads that owner's request file, verifies the
exact home/revision/model and dispatcher authority, refuses expired/cancelled/
answered requests and refuses an existing actor folder. Its wrapper embeds the
request authority once; there is no ordinary-owner fallback. Wake results also
require `requestId` and the returned actor folder; a verified result is written
to that owner's matching response file only while the request is eligible.
Response bytes are prepared privately and published atomically without replacing
an existing response. Actual terminal execution history remains recordable after
expiry, cancellation or a prior answer, with the true outcome and interval;
inactive requests are not answered or resurrected, and duplicate execution
history is refused. Never fabricate a wake when none is
requested. Helpers are exported from `multi.mjs`; root owns collaboration
creation, cancellation and actual completion attestation.

Use `readMultiExecutions(multi)` and
`multiEvidence({multi, executions, speech})` for original deadlines, actual
execution intervals, slot delays, observed overlap, per-home dispatcher request
and bridge-result rows, and distinct observed/completed wake counts. This is
an evidence summary, not an automatic behavioral PASS. It attributes each
expected own-name utterance to its public body and owner, preserves duplicates,
all other utterances and the six inactive bodies' speech. Command journals and
film still require review for unasked acts and correct timing; public stream
speech time is not silently converted to wall time.

For this mode the owned observer records each newly appended public utterance
and all 15 body lineages during the film. The inspected candidate stream helper
retains speech without a cap; repeated identical utterances remain separate.
A shrinking retention list fails observation instead of silently dropping
speech. The wide film must show readable relevant action; public stream rows
cannot substitute for inspected, uncut real-speed video. Inspect framing before
the owner asks and retain film through every owner's final required evidence.

Before session cleanup, root must stop/wait for every actual director and
record its terminal outcome. Session cleanup closes all three command scopes
before the existing fixture closes all five homes. Independently verify every
home's jobs disabled/removed and all owned daemon PIDs exited; helper resolution
alone does not establish cleanup. Report 21 public Souls, 15 directed Souls,
three actual directors and six inactive Souls only if observed. Throughput,
even/uneven load and broader behavior remain UNKNOWN. This stage is authored;
no several-director film or runtime result is implied.
