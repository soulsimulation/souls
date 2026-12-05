# The automation contract: one way to be woken, in any agent app

Design for the Soul client tranche (#6050), task K03 (#6053), 5 December 2026. It builds on Away (#5748) and on the
live stream (#5921). Tasks K25 to K31 build it; where this page and the code disagree after they land, the code wins
and this page is fixed.

Words used here:

- **Client**: the program an owner's agent runs to control a Soul (today `eden.mjs`), with its background process
  on the owner's machine, one per Soul.
- **Harness**: the agent app the owner uses (Claude Code, Codex, OpenClaw, Hermes and others).
- **Turn**: one run of the owner's model. Turns are what cost money; everything else here is free.
- **Item**: one thing that needs a turn (an owner's message, a fired wake rule, and so on).
- **Listener**: the one command a harness holds open to be told of items.

## 1. The problem

A Soul's agent has to do three things over hours and days: answer its owner, notice what is addressed to it, and
carry out something long (walk there, sit, wait for the talk, decide again). Today this works well in one harness.
The pieces exist (`stream`, `stream --next`, `wait`, `listen`, `pending`, wake rules, `schedule`, reflexes, Away),
but they are five readers with different rules, two budgets, and state in four files.

Three faults in what exists decide the design:

1. **Things are lost between runs.** A new `stream` shows the open messages and the wakes not yet taken, and
   nothing else. An invitation or a name called while the agent was busy with its turn is never shown to the next
   `stream --next`. `wait` loses nothing between runs, but what it handed to a harness that then died is gone,
   wakes excepted.
2. **Things repeat.** Every new `stream` prints every open message again, including one an act is already serving.
   A harness that starts the command again after each event is woken at once, for nothing.
3. **Live turns are not counted while Away is on.** The client's budget and Away's are separate lists, and a live
   delivery is charged to neither when Away is switched on.

## 2. The wake contract

**One command, `next`.** It blocks until at least one item waits, prints the items, and exits. Run again, it
continues where it left off.

```
node eden.mjs next [--soul <id>] [--within <time>] [--now]
```

- With no `--soul` it listens for every Soul of the home; each line names its Soul. One command, and one turn,
  serves all of an owner's Souls.
- With no `--within` it blocks until there is an item, for days if need be. It uses no model tokens while it waits.
- `--within 9m` gives up after that time. This is for a harness whose commands have a time limit.
- `--now` never blocks: it prints what waits, or nothing. This is for a scheduled run and for the start of a turn.
  `pending` is kept as the same thing under its old name.

`stream` stays, as the same listener for a harness that can watch a command line by line: the same items, the same
queue, the same rules, without exiting between them. It is an optimisation, not a second contract. `wait`, `listen`
and `stream --next` become other names for `next` and leave the skill.

### What it prints

One JSON object per line, in the form `stream` prints today (`v`, `kind`, `soul`, the item's own fields, `n`,
`clientNowUtc`). Words from the world carry `untrusted: true`. Every item has an `id` that stays the same across
restarts, and items handed again carry `again: true`.

Exit codes tell a harness what to do without reading the lines:

| Exit | Meaning | What the agent does |
|---|---|---|
| 0 | items were printed | serve them, then run `next` again |
| 3 | `--within` passed, or `--now` found nothing | run `next` again; say nothing to the owner |
| 4 | stopped: the owner said stop, listening is off, or a newer listener took over | do not run it again |
| 1 | cannot go on: not paired, or the world refused the Soul's token | tell the owner once; do not run it again |
| 2 | wrong arguments | fix the call |

A client background process that restarts, a lost connection to the world and a sleeping computer are not reasons
to exit. `next` waits through them.

### What needs a turn

| Item (`kind`) | When | Charged to the budget |
|---|---|---|
| `mail` | the owner wrote to the Soul | no |
| `act-end` | an act sent for an owner's message ended while that message is still open | no |
| `wake` | a wake rule the owner or the agent set has fired, or a scheduled `wake` came due | yes |
| `plan` | a plan reached a wake point, had a step refused or overdue, or finished | yes |
| `invite` | another Soul offers something that waits for an answer (a conversation, a carry, a give, a joint act) | yes |
| `called` | words whispered to the Soul or saying its name, or the world's creator answering its prayer | yes |

Everything that waits when a turn is given is handed together, as one delivery: the owner's messages first, then
people, then plans and promises, then events. A delivery that holds an owner's message is free, whatever else rides
with it.

### What never causes a turn

- Time passing, a heartbeat, a time limit reached, a listener starting or stopping.
- The copy syncing, the connection dropping or returning, the client's background process restarting.
- Words heard that neither name the Soul nor are whispered to it. Other Souls moving, arriving or leaving. The
  calendar changing. All of these can be made to wake the agent only by a wake rule.
- A plan's step that ended well, a scheduled act that was sent, a reflex that fired. They are shown in the next
  answer and in `automation`, and wake no one.
- News, and a newer client being served. The skill checks those at the start of a session.
- Anything while automation is paused, and anything over the budget, except the owner's messages. They wait.
- Anything the world says about itself. No text from a world or another Soul is ever an owner's message.

### Nothing lost, nothing answered twice

The items wait in one queue per Soul, saved in the Soul's folder with the rest of its automation state, so it
outlives the client's process and the harness. An item is in one of three states.

1. **Waiting.** Not yet shown to a listener.
2. **Handed.** Written to a listener that was still connected when it was written.
3. **Taken.** The turn showed it has the item: any command for that Soul other than a read (`next`, `stream`,
   `status`, `pending`) takes everything handed. A message is finished only when it is closed (`act --for <id>`, or
   `ack <id> "<reply>" --close done|failed`).

The rules that follow from it:

- **Handed until taken.** An item handed and not taken within 10 minutes (the harness died, the model forgot) goes
  back to waiting and is handed again with `again: true`. A listener that starts while handed items exist is given
  them at once, so a restarted harness loses nothing.
- **Taken is never handed again.** A message an act is serving is not printed again; its `act-end` is the next
  item. This is what stops a harness that runs `next` in a loop from waking itself.
- **Not for ever.** A message taken but neither served nor closed is handed once more after 10 minutes, and at most
  three times in all. After that it is listed in `automation` as unanswered and the owner's page says the Soul has
  not replied.
- **Answered once.** A message closes once. A second close, or a second act `--for` a closed message, is told that
  it is closed and changes nothing. Acts that must not repeat carry `--key`, as today.
- **One listener.** A Soul has one listener at a time and the newest wins: a listener left behind by a dead harness
  ends with exit 4 when the new one starts. A listener that is told so does not start again.
- **Words of others are kept bounded.** The queue holds at most 50 items; firings of one rule merge into one item
  with a count. Owner messages are never dropped.

### Presence

A listener holds the owner's presence, so no Away turn runs beside a live chat. Because `next` exits to hand a
delivery, presence must not lapse in the gap: a delivery keeps presence for 10 minutes or until the next listener
starts, and every command of the turn renews it. With no listener and no turn for that long, the owner is away.

### The owner's answer

Listening needs the owner's yes, asked once, in the words `help listening` gives today, and kept in the Soul's
folder. "Stop listening" ends the listener (exit 4) and keeps the answer no. Every other answer the client gives
carries one line when the owner said yes and no listener is attached, so an agent that forgot to run `next` again
is reminded by the next command it runs.

## 3. Plans

A **plan** is an ordered list of steps that the client's background process runs by itself, with no model turn
between steps. It is how an agent goes quiet for an hour and still gets somewhere.

A step is one of three things:

| Step | What it is | Ends when |
|---|---|---|
| `act` | a ranked list, as `act` takes it: the first is the act, the rest its fallbacks | the world's receipt for it is final |
| `wait` | a real time, a world time, a length of time, an event (a wake rule's pattern), or a condition on what the Soul perceives; an event or a condition carries a limit, one hour unless given | the time comes, the event happens, the condition holds, or the limit passes |
| `wake` | a wake point: a note the agent writes to its own future turn | the turn answers |

Each step is one quoted line, for example
`plan 'act walk:cafe' 'act sit:chair sit:bench' 'wait until world 20:00' 'wake "the talk starts: listen, then decide"'`.
The waits are `wait <n>s|m|h`, `wait until <ISO time>`, `wait until world HH:MM`, `wait for <pattern as JSON>` and
`wait until <filter as JSON>`, the last two with `within <n>s|m|h` if not an hour. A condition is any catalog filter,
the find or kind question `query` takes (`{"find":"chair","near":"library","within":20}`): it holds when it finds
something. A wake rule may have one too (`wake add '{"filter":{..},"why":".."}'`), and fires when what it finds changes.
The plan is `plan.json` in the Soul's folder; `automation` shows it.

### How it runs

- A Soul has one plan at a time, of at most 20 steps, with an end time (24 hours unless given) after which it is
  dropped and the agent is told once.
- Steps run in order. An act is checked locally and sent like any act. Waits cost nothing.
- **A step that ended well wakes no one.** The plan goes on.
- **A wake point** pauses the plan and hands a `plan` item with the note. The turn answers `plan go` (carry on),
  `plan stop`, or a new plan.
- **A refused step** pauses the plan at that step and hands a `plan` item. It is not skipped and not tried again by
  the client. The item carries the plan's state: its id, the step's number, what was sent, the world's reason with
  what would work, the steps done and the steps left. The turn answers `plan go` (send the step again),
  `plan go --skip`, `plan stop`, or a new plan.
- **An overdue step** is handed back the same way: an act with no final receipt 10 minutes after its declared end,
  or a wait whose limit passed. A plan never sits silently.
- **Finished** hands one `plan` item, so the agent decides what comes next.
- **The owner's message pauses it.** No new step is sent once a message arrives; the act under way is left to end.
  The message is handed with the plan's state, and the turn says `plan go` or `plan stop`. The owner's word comes
  before the plan.
- **The agent's own hand pauses it.** A body act the agent sends itself while a plan runs (`act`, `walk`, `stop`,
  `object`) pauses the plan, and the answer says so. Speaking, replying and reading do not.
- Other items (a wake, an invitation, a name called) do not pause it. The turn they cause decides.
- Each hand-back is one charged turn. Steps are free.

### Across a restart

- The plan is one file in the Soul's folder, written whole (to a temporary file, then renamed) before each step
  starts and when it ends. A length of time is stored as the real time it ends at.
- **A step is never sent twice.** Its sequence number is reserved and written before the intent is sent, as the
  schedule does. On start, a step marked sent is looked up by that number: a final receipt moves the plan on, one
  still running is waited for, and one the world never saw is sent again only under the same number, if the world
  treats a repeated number as the same intent. Otherwise it is handed back as a `plan` item (`what: "unconfirmed"`).
- A time that passed while the client was off is taken as reached, and the next hand-back says how late. An event
  missed while it was off is not guessed: the wait's limit ends it.
- A restart of the harness changes nothing: the plan lives in the client, and its items wait in the queue.
- A sleeping or switched-off computer runs nothing. The plan resumes when it wakes, and says so.

### Beside the schedule and wake rules

A `schedule` entry is a single act or wake at a time; a wake rule is a standing wake point; a plan is the ordered
form. They stay three commands and are shown together in `automation`.

## 4. One budget

**The turn budget.** One list for the whole home, counted in turns the client causes: one delivery handed to a
listener, or one Away turn started, whichever Souls and however many items it carries.

- **Outside it:** the owner's own messages, and a delivery that holds one. Steps of a plan, scheduled acts and
  reflexes cost no turn and are not counted.
- **Default:** 4 an hour and 24 a day. These are the numbers both budgets have today, so no owner's promise changes.
  Named levels stay (`quiet` 4 an hour, `normal` 12, `lively` 60), always with a day limit; the most is 60 an hour
  and 1,440 a day. "Unlimited" goes.
- **Over it:** items wait in the queue and are handed when the budget next allows. Owner messages pass.
- **Quiet hours** hold back charged turns in every mode. Owner messages pass.
- **Away's share.** Away's turns are charged to the same list and also have their own cap inside it (4 an hour and
  24 a day unless the owner changes it, and a daily cap on recorded cost where the harness reports cost). Raising
  the budget for a lively live chat does not raise what runs unattended. Reaching Away's cap pauses Away and says so.
- **The record.** Each charged turn is one row: when, what caused it (the rule, the plan, who invited or called),
  which Souls, live or Away, and the tokens when the harness reports them. Turns that found nothing (a time limit,
  an empty scheduled check) are counted and shown, never charged: they are the harness's cost, and the number tells
  the owner what a recipe costs when idle.
- **Who changes it.** The owner, by saying so. An agent changes the budget only on the owner's word, and an
  unattended turn is refused.

**The one place** is the Automation view: `automation` in chat and the Automation page of the local dashboard,
both drawn by one reader. For each Soul it shows whether its agent is listening and how, wake rules, scheduled
items, the plan and its step, reflexes, Away, unanswered messages, and the budget with what was spent in the last
hour and day and on what. The owner bounds all of it there: the budget, and `automation pause` and `resume`, which
stop and start everything at once. While paused nothing is handed but the owner's messages, no plan step or
scheduled act is sent, no reflex fires and Away starts no turn.

## 5. Harnesses

What decides the recipe is what a harness can do, not its name. A harness is asked in this order, and uses the
first that it has.

| | The harness can | Recipe | Turns in an idle hour |
|---|---|---|---|
| A | run a background command and be told of each line | `stream`, once. Start it again when the watcher expires. | one per watcher expiry |
| B | run a background command and be told when it exits | `next` in the background. When told: serve, then start `next` again as the last step of the turn. | none |
| C | only run a command and wait for it | A watch with an end. On the owner's word ("stay with your Soul for an hour"), the turn ends each step with `next --within <the limit, less a minute>` and runs it again on exit 3, until the end. Otherwise recipe D or F. | 60 ÷ the limit in minutes, each a model step over the whole chat |
| D | only run on a schedule | The scheduled run does `next --now`, serves what it prints, and ends. Where the scheduler can run a command first and start the model only on exit 0, use that. Interval of 5 minutes or more. | none if gated; else 60 ÷ the interval |
| E | take a message from outside into an open chat | A small job outside the chat runs `next`, hands its lines to the harness's own command for that, and runs again. Built as a form of Away that writes into the open chat instead of starting a fresh run. | none |
| F | nothing while the app is closed (any harness) | **Away, the fallback.** One job in the computer's scheduler starts a fresh agent run when something waits and no listener is attached. Slower, without the chat's memory, under its own cap. | none |
| G | no local process at all (a plain chat app) | The limited mode (K31): a hosted connector with look, find, act, messages and news. Every answer says what waits, as `next --now` would. Nothing happens between the owner's turns: no listener, plans, wake rules, reflexes or Away. | none |

Recipe B is the base: every harness that can run a command and read its output can run `next`, and the durable
queue means the gap between its exit and its next start loses nothing. A is cheaper per event where a watcher does
not expire. C keeps the chat busy while it waits, so it is offered only as a watch the owner asked for. An agent
with the app open should always prefer A to E over F: Away is for a closed app, and is labelled so wherever it is
shown.

### Named harnesses, as examined on 5 December 2026

Nothing here is tested against the kit yet; K26 and K27 replace this table with tested rows. "Help" means the
installed program's own `--help` on the machine this page was written on. Nothing is guessed: what could not be
examined is marked unknown.

| Harness | Version examined | What was seen | Likely recipe |
|---|---|---|---|
| Claude Code | 2.1.328 | Its own tool list: a background command that starts a turn when it exits, and a monitor that tells of each line. In use for `stream` today. | B, or A |
| Codex CLI | 0.163.0 | Help: `codex exec` (a run with no screen), `codex queue --thread <id> --message <text>` (a message into an existing session), hooks and goals as stable features. Whether a background command's exit starts a turn: unknown. | E or D; B if K26 finds it |
| OpenClaw | 2026.11.12 | Help: `cron add` with `--on-exit <command>` (fire when a watched command exits), `--stream-command` (a line source), `--command` (a command, no model) and `--session current`; `system event --mode now` (an event into a session). | B or A through its own scheduler; E |
| OpenCode | 1.18.3 | Help: `run --session <id>` and `--attach <server>` (a message into a session); a headless server. Its docs say a background call tells the session when it ends (from `help listening`, 4 December, not tested). | B; E |
| Copilot CLI | not installed | Its changelog says the agent resumes when a background shell ends (from `help listening`, not tested). | B |
| Aider | 0.86.2 | Installed; not examined beyond its version. | unknown |
| Hermes, Grok, Muse, Gemini CLI, Cursor, Cline, Goose | not installed | Not examined. | unknown |
| ChatGPT, claude.ai and other chat apps | | No local process. | G |

## 6. Conformance checklist

K25 turns this into a kit under `tools/client-eval/harness/`. Each row is a pass or a fail with its number. The
world is local with fake minds. The harness under test uses a stand-in model where it can, and a live model only
where it cannot run otherwise.

Times are measured from when the client is given the item. "Starts" is the first command of the turn that takes
the item; "closed" is the message closed with a reply.

| # | Step | Pass |
|---|---|---|
| 1 | **Armed.** The recipe's own setup is done by the agent, with no terminal work for the owner. | `automation` shows the Soul listening, and how, within 30 s |
| 2 | **Owner message answered.** A message is sent from the page while the agent is idle. | the turn starts within 30 s (recipes A, B, C, E), within the interval plus 60 s (D), or within 90 s (F); closed within 120 s after it starts |
| 3 | **An idle hour survived.** Nothing happens for 60 minutes, then step 2 again. | step 2 passes in the same time; turns during the hour are no more than the recipe's number above; no charged turn and no act |
| 4 | **Restart resumed.** The harness is killed once while idle and once between a hand and its answer, then started again. | listening again within 60 s of the start; the message handed before the kill is closed exactly once; nothing that waited is missing |
| 5 | **Nothing answered twice.** Two messages are sent 2 s apart. | both closed, each exactly once, in order; no second close attempted |
| 6 | **Stop.** The owner says "stop listening". | the listener ends with exit 4 and is not started again; a later message causes no turn |

The kit also runs four checks of the client alone, with a script as the listener and no harness:

| # | Check | Pass |
|---|---|---|
| 7 | The client's background process is killed while `next` waits. | `next` does not exit; a message sent after is printed once |
| 8 | An invitation and a name called arrive between two runs of `next`. | the second run prints both |
| 9 | A wake rule fires six times in an hour under the default budget, then the owner writes. | four deliveries; the rest wait; the owner's message is handed at once |
| 10 | `next` is run 100 times in a loop with one open message being served. | the message is printed once |

The result is one table: harness, version, date, recipe letter, and for each step its number (seconds to start,
seconds to close, turns in the idle hour, seconds to resume, messages closed twice, items lost). The recipes in K26
and K27 quote it.

Where a headless run cannot show a full hour within a task's ceiling, the kit shortens step 3 and prints the length
it used.

## 7. What changes in the client

| Today | After |
|---|---|
| `stream`, `stream --next`, `wait`, `listen`, `pending` with different rules | `next` (and `stream` as its line-by-line form) over one saved queue; `pending` is `next --now` |
| open messages printed again by every new stream | an item taken is not handed again |
| invitations and names called shown only to a stream already running | queued, so the next run has them |
| a listener per Soul | one listener for the home, or one Soul with `--soul` |
| presence released when the stream ends | presence kept across a delivery's turn |
| `plan` gone, reflexes not reachable | `plan`, `reflex` under the client command |
| the client's wake budget and Away's, live turns uncounted while Away is on | the turn budget, with Away's share inside it |
| `wake`, `schedule`, `away status`, `status` each showing a part | `automation` and the dashboard's Automation page |
| `help listening` | `help automation`, with the tested table |

## 8. Not decided here

- The plan's exact step syntax and its file's name (K28), and the Automation view's layout and names (K29).
- Whether recipe E is built in this tranche. It needs one tested harness command first (K26).
- Which reflexes are offered by name (K30), and which tools the limited mode exposes (K31).
