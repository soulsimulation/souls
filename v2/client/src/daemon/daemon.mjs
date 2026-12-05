// The resident daemon (Engine v2 R6, #2700): one process per Soul on the owner's machine. It holds the Soul's token
// and its copy's cursor, and keeps the gateway's socket (I1) open between model turns, so a harness may close
// between turns and the Soul stays current.
//
// - **Started by the first command** (`client.mjs`), detached in its own session, so it outlives the chat that
//   started it. Its token comes from credentials.json, never from an argument or an environment variable.
// - **One per Soul.** `runtime/daemon.lock` is created exclusively; a second start while the first lives is refused
//   as `daemon-already-running`, naming the Soul and the pid.
// - **Commands on a Unix socket** (`runtime/daemon.sock`), one JSON line each way. No TCP port.
//     {"op":"status"}            where it is: connected, cursor, intents sent and answered, memory, and the world's
//                                clock from its copy (E7b, #3516, `../clock/clock.mjs`): `clock` and `worldUs`, now
//     {"op":"act","verb":"...","target":"<scope hex>-<counter>"}  builds the next intent (the target optional) and
//                                sends it once (now, or at the next sign-in)
//     {"op":"read"}              gives and clears what happened since the last read (it never wakes the model)
//     {"op":"stop"}              ends the process (the thin command's `quit`); answered once nothing more is written
//     {"op":"query","questions":[..],"budget":n}   #3704: several reads of the copy, each answered in turn (reads.mjs)
//     {"op":"catalog"} | {"op":"context","words":"..","cursor":n}   #3704: the kinds in the copy; its named targets
//     {"op":"batch","reads":[{"op":..},..]}       #3704: several read ops in one call, each answered as alone
//     {"op":"halt","sequence":n}  #3705, the thin command's `stop`: a `souls:cancel` ending this Soul's own act (the
//                                 newest still going, or `sequence`) where it stands
//     {"op":"receipt","sequence":n}   #3705: that intent's receipt, as its answers came (the newest sent by default)
//     {"op":"events","since":n}  #3705: the events numbered after `since`, kept or not yet taken; takes nothing
//   and R7's (#2701), each answer ending with `at` (the copy's version) and `changed` (what changed since the answer
//   before, by name, capped, the rest counted), the copy brought current first (#4700: a Soul's copy a compare confirmed
//   within 1 s, holding its own writes, is current already; a copy nothing confirmed for 3 to 5 s is compared unasked):
//     {"op":"look"}                       the brief (`../brief/brief.mjs`)
//     {"op":"find","words":"..."}         one search over the copy (`../find/find.mjs`)
//     {"op":"act","verbs":["a","b"]}      a ranked list: the first is the act, the rest its fallbacks, each on `target`
//     {"op":"wait","seconds":30}          returns when something addressed to this Soul happened, or at the timeout
//   and C4's (#3368), each sent once as `act` is, its answer arriving as an event (`answer` 1 is a receipt):
//     {"op":"say","words":".."}           words out loud, T8's `{23: words}` in parameter 1 (V1b, #3361); with
//                                         "loud":true a shout, heard farther (C26, #3689); with "to":"<name|id">
//                                         [and "gesture":"<g>"] then the body turns to that Soul, or plays its kind's
//                                         gesture form <g> toward it; an unknown name or gesture sends nothing
//     {"op":"whisper","to":"<id>","words":".."}  words to one listener's body alone
//     {"op":"lie","this":"<id>"}          lie down on a bed (worldd's bodies, as a sit)
//   and #3604's, sent once as `act` is: E4's set-down of a held thing, `word` one of the placements words (`here`
//   when absent), `anchor` the thing it names, `facing` a node's id or `to_wall`:
//     {"op":"set-down","this":"<id>","word":"here|next_to|on|..","anchor":"<id>","facing":"<id>|to_wall"}
//   and C6's (#3390): once current on each socket it subscribes, over the gateway's view subscription (#3292), to its
//   own body followed, and the world addresses to it each utterance that body hears, with the words it may read. Each
//   is an event `{"kind":"heard","from":"<body id>","name":..,"words":..,"whisper":bool}`: it wakes a `wait`, is in
//   the next `look`'s brief (`heard`, quoted as data), and reaches the reflexes as `souls:said` (`toMe` for a
//   whisper), whose intents are sent once, as `act`'s are. Its own words are not heard back.
//   and R9b's (#3201): the same subscription, at `sampled`, brings the entries of the bodies near it (R4 rule 2). An
//   entry that changes the world brings the copy current by hash (R5's compare and descend, `follow` in `status`'s
//   `follows`), so the copy follows the world between commands; each named event goes to the reflexes (`toMe` when a
//   field names this Soul's body) and to R14's memory feeder (`../memory/feeder.mjs`), as each heard utterance does.
//   An event reaches the reflexes once by its entry's sequence and name, however it arrived and across drops; after a
//   drop the copy is brought current by hash, since the items missed while away are not replayed.
//   and R10's (#2702): every answer carries `age`, and `gap` and `stale` while its copy is not known current, or
//   `unchangedMs` when its world has written nothing for a while (`age.mjs`); each command, send and answer goes into the
//   local trace (`../stats/trace.mjs`), which nothing sends anywhere:
//     {"op":"stats"}                      per achieved intent: commands, bytes printed, first-send result by cause
//   and R13's (#2753), wake rules on R9's events within the owner's budget (`../wake/wake.mjs`), and the owner's
//   messages from the mailbox, which reach `wait` as `mail` events whatever the budget:
//     {"op":"wake","do":"add|remove|budget|list",...}   the wake rules; `wait` hands the queued wakes as `wakes`
//     {"op":"act",...,"for":"<message id>"}           this act serves that message: its outcome closes it
//     {"op":"event","event":{...}}                    an event as R9's matcher takes it, until frames carry them
//     {"op":"pending"}                                R20's (#3328) check for a scheduler: `due` when a message is
//                                                     open or wakes can be handed now; it sends and takes nothing
//     {"op":"pending","list":true}                    C15's (#3685): the open messages, and what arrived since the
//                                                     last read (taken, as `wait 0` takes it), with no wait; then, as `brief`,
//                                                     the brief `look` gives (#3782), so a turn needs no `look` first
//     {"op":"ack","id":"<message id>","reply":"..","close":"done|failed"}   C15's: a reply that answers the message
//                                                     with no act, closing it `done` or `failed`; with no `close`, an
//                                                     interim note to the owner's page, the message left open (#3781)
//   and G11's (#3335), prayers, the mailbox's other direction: a request goes to the gateway as a text frame and the
//   directory's reply comes back on the socket (`n` matches them); an answer to this Soul's prayer arrives as a
//   `prayer-answered` event, which wakes a `wait`, its words quoted as data. A creator's daemon lists and answers:
//     {"op":"pray","words":".."}          a prayer to the world's creator, at most 2,000 characters
//     {"op":"prayers","all":bool}         a Soul's own, waiting or answered; a creator's, waiting first (all: answered too)
//     {"op":"answer","id":"p_..","words":".."}   a creator's answer, at most 4,000 characters
//   and C14's (#3684), the Soul's public status line (today's `now`), kept by the directory and shown on the Soul's
//   page and its owner's, set the same way through the gateway:
//     {"op":"now","text":".."}            sets it: one line, at most 140 characters; empty or null clears it. A line
//                                         holding an open owner's message is refused (`now.owner-words`)
//   and E26's (#3329), conversations (`../converse/converse.mjs`): an invitation to this Soul, a decline or lapse of
//   its own offer, or the lapse of one it was asked (with `from` and a `note`), is an event `{"kind":"conversation","what":"invited|declined|lapsed","conversation":"<id>",..}`
//   (0.135: an answer to an offer of another activity goes by that activity's kind and word, `together` and `touch`;
//   each word of an activity this Soul is in, which the world addresses to its members, is `joined`, `started`,
//   `left`, `ended`, `expired` or a carry's `set-down` with its `why`, every Soul by name: `../together/members.mjs`):
//     {"op":"converse","do":"start","with":"<body id>","words":"..","private":bool}   the offer and the opening line
//     {"op":"converse","do":"accept|decline|leave","conversation":"<id>"} | {"do":"say",...,"words":"..","private":bool}
//     {"op":"converse","do":"list"}       the conversations in the copy
//   and #3703's, today's calendar read from the calendar items the world publishes as things (`../schedule/world.mjs`):
//     {"op":"whatson","hours":3}          what is on now or within that many real hours, and who is where
//     {"op":"calendar","do":"list|interest|not-coming|add",...}   the items; interest/not-coming/add send the item's
//                                         show_interest, drop_interest or post form through `act`
//   and R16's (#2817), from the world's public history (`history` in its config) and the Soul's memory, the copy as
//   it is (naming only), so it ends with `at` and not `changed`:
//     {"op":"history","at":"<place>"} | {"thing":"<id>"} | {"soul":"<id or name>"}, "since"/"until": world µs
//   and R8's (#2703), checking with R2's form rules on the copy (`../check/`), kind entries from `<home>/kinds/`:
//     {"op":"can","intent":{"verb":"..","this":"<id>","form":".."}}   yes, no with the reason, or unknown, and `current`
//       (a move, `<ns>:walk|sit|lie|rise` with `this` and a walk's `point`, is checked with the world's own move
//       check instead, C14 #3442: `moves.mjs`)
//     {"op":"can","acts":["sit:<id>"]}  and  {"op":"act","acts":["sit:<id>","sit:<id>"]}   C10's (#3414): the thin
//       command's words, each candidate on its own target, thing arguments after their act (`actsOf`)
//   and #3686's, today's inspect and object, from the copy as it is and the kind entries in `<home>/kinds/`
//   (`../check/offers.mjs`), asking the world nothing; an unknown id or offer is refused with `did_you_mean`:
//     {"op":"inspect","this":"<id>"}      what the thing is, its state, and its own offers with their parameters; an
//                                         activity's members and leave, a bay's slots (0.135: the copy brought current)
//     {"op":"object","this":"<id>"}       the same; with "action":"<offer>","args":["<name>=<value>",..] that offer
//                                         goes through `act` (`acts: ["<offer>:<id>", ...args]`)
//   and G7's (#2796), for a world's creator (a `creator-` token), the world's kinds text from `<home>/kinds/<world>.kinds`:
//     {"op":"describe"}                   the copy's nodes (id, kind, parent) and what each kind admits
//     {"op":"space"}                      every node's name, kind, parent, pose and shape (outline, solids, slots,
//                                         scale): what `where`, `clear`, `free` and a words-`look` read (#5006)
//     {"op":"check","ops":[...]}          G1's checks of a batch on the copy as it is: asks the world nothing
//     {"op":"fields","node":"<id>"}       a node's fields as the copy holds them, the zone's root when no node
//                                         (#3701: district plans and build claims are root fields 140 and 141)
//     {"op":"edit","ops":[...]}           the copy brought current, checked, sent as T10's edit intent (G1b) planned at
//                                         its version, and its answer awaited: the ids of the names placed, or the
//                                         refusal and the operation that failed. An op is {op: place, name, kind,
//                                         in, at: [x, y, z] mm, slot, fields}, {op: move, node, at}, {op: set, node,
//                                         field, value} or {op: remove, node}; a kind by its plain name. With "claim":"<claim
//                                         id>" (check too), the batch is sent under that build claim (#3701)
//     {"op":"act","verbs":[{"verb":"..","this":"<id>","form":".."}, "..."]}   each candidate with a form is checked
//       again at send time on a copy brought current; a current `no` drops it; none left is `stopped-locally`, with
//       what changed, and nothing is sent. Unknown, a bare verb or a copy not current never stops a send. The
//       intent's basis is the version the model was last shown, not the send-time version.
//   and R15's (#2757), the Soul's own schedule (`../schedule/schedule.mjs`): the owner's `memory/schedule.md`, read
//   again when it changes and real times checked each second. World times use one deadline from the copy's published
//   mapping/calendar, re-armed after sync or a rate change (R15b); very long timers stay within Node's limit. An entry's
//   acts are checked (R8) and sent with no model turn; a wake goes through R13's budget. A change entry fires on R9's
//   events (the `event` op, and what this Soul hears). Each occurrence is marked on disk with its sequence before
//   it is sent. What was missed while the daemon was off is listed once, in the next answer, as `missed`.
// - **Another client of this Soul** signing in takes the Soul (the last device wins): the gateway closes this socket
//   as `agent.replaced` (4001), and this daemon does not take it back by itself, so two clients do not take the Soul
//   from each other several times a second. Its answers say so (`gap.why` `replaced`, `status`'s `replaced`), a `wait`
//   is woken by a `replaced` event, and its agent's next command (not a wait, a read, a status or a stop) signs it in
//   again. Meanwhile it asks every REPLACED_RETRY_MS (5 min) whether the Soul is free (`?free=1`): the gateway closes
//   that sign-in as `agent.held` while a live socket holds the Soul, and signs it in once none does, so a client left
//   off when the other one went comes back by itself and never takes the Soul from a live one. The two share the
//   world's one numbering of the Soul's intents (#4978): each sign-in's outcome names the newest sequence sent for the
//   Soul, and one that took it from the other numbers after it (`numberAfter`); the other's answers, replayed on a
//   resume, are not taken for its own. An act it held for a sign-in the other then took, or sent after the gateway
//   last read its socket, is refused here as `agent.replaced`; one the gateway reads after is refused there.
// - **Reconnects** with growing, randomised waits (from 100 ms to 5 s) and **resumes** from its cursor (R5 rule 1; the
//   gateway replays what it kept after it, and after the frames it counted as applied at it: `seen`, #3346). A
//   socket not signed in within 5 s is given up and another started; one it gives up after (a sync unanswered and
//   nothing received for 10 s, 60 s on a link found slow) is let go at once, and acts wait for the next sign-in
//   (#4980). One whose frames still arrive while a sync's answer is late is behind, not gone: it stays, says
//   `gap.why` `behind`, and its acts go on it (#4979: on a link slower than the world's speech, reconnecting only fell
//   behind again). Frames heard only in the first second of the sync were already on their way and are no such
//   sign: a network that stalls then is let go 10 s after the last of them, not found slow. One the gateway let go for a full queue is closed as `agent.behind` (1013): it signs in again at
//   once, and answers say `gap.why` `behind` until its copy is current again (#4979). A `wait` under way is told when
//   a signed-in socket is lost (`{"kind":"disconnected","say":..}`, with `"why":"behind"` then) and when the next is
//   current (`{"kind":"reconnected", "gap_ms":..}`), once each a gap (#4977). Every frame is built and read by
//   replica's WASM build (`wire*`).
// - **Holds a copy of its scope** (R5's `sync::Copy`, in WASM memory). On a fresh stream, when the gateway answers
//   `stream.cannot-resume`, or when it holds nothing yet, it compares and descends through the gateway (R5b, #3164),
//   up to SYNC_WINDOW requests in flight (N12), then takes the hashes' version as its cursor and carries on with the stream. It counts as
//   connected, and sends intents, only once its copy is current. K07: the copy is saved in the runtime folder and
//   loaded at start (`saved-copy.mjs`), so a restart compares from what it knew and fetches only what changed.
// - **Each intent is sent at most once**: its sequence is written to disk before it goes out, and nothing resends
//   it. An intent sent and not answered by the next sign-in stays `unanswered` in `status`.
//
//   node v2/client/src/daemon/daemon.mjs --home <.souls> --soul <id> --pkg <replica wasm-bindgen pkg> [--ready-fd <n>]
//   (--ready-fd: a pipe it writes `ready` to once it listens, then closes: how the command that started it knows)

import { appendFileSync, closeSync, existsSync, openSync, readFileSync, renameSync, rmSync, statSync, writeFileSync, writeSync } from 'node:fs';
import { createServer } from 'node:net';
import { AsyncLocalStorage } from 'node:async_hooks';
import { Away } from './away.mjs';
import { KeptInbox } from './inbox.mjs';
import { randomBytes } from 'node:crypto';
import { bellOf, bellView } from '../away/bell.mjs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { atSocket, clientOf, readSeat, runtimeOf } from '../home/home.mjs';
import { BRIEF_MOST, QUOTED_NOTE, brief, changedBlock, heldBy, holdingOf as heldIn } from '../brief/brief.mjs';
import { changedBetween, decode, forgetTaken, posesOf, rowsOf, sequenceOf, takeRecords } from '../brief/copy.mjs';
import { find } from '../find/find.mjs';
import { publicNameHydration } from '../find/public-names.mjs';
import { achievedOf, causeOf, openTrace } from '../stats/trace.mjs';
import { REPLY_AFTER_CLOSE_MS, closesOf, keepEnd, noteReplaced, replyAfterClose, servedEnd } from './served.mjs';
import { STREAM_KINDS, lineOf, listeningOf, mailLine, setListening, wakeLine } from './stream-lines.mjs';
import { NextQueue } from './next-queue.mjs';
import { rankedArgs, receivedParams } from './ranked.mjs';
import { stats, transcriptOf } from '../stats/stats.mjs';
import { FOLLOW_AGAIN_MS, FRESH_MS, ageOf, followsAgain } from './age.mjs';
import { moveForm, moveVerdict, seatedAfter } from './moves.mjs';
import { BATCH_MOST, BATCH_READS, catalog, context, metresFrom, query } from './reads.mjs';
import { browse } from './browse.mjs';
import { climbNamed, nothingToStandOn, placeAt, placesIn, rowsWithPlaces } from '../view/ways.mjs';
import { mapOf } from '../home/map.mjs';
import { pageNamesOf, withPageNames } from '../find/page-names.mjs';
import { placeCheck } from '../view/in-place.mjs';
import { CURRENT_MS, candidateOf, canOf, isCurrent, judge, sift } from '../check/check.mjs';
import { aboardOf, aboardWords } from '../check/aboard.mjs';
import { wireArgs } from '../check/other-slot.mjs';
import { ORDER_ENDED, STUCK, stuckOf, whyOf } from './stuck.mjs';
import { afarFor, afarOf, satInOf } from './afar.mjs';
import { definedIn, kindsHeld, stateOf } from '../check/state.mjs';
import { activityHelp } from '../help/activity.mjs';
import { folderStamp, keptKinds, keptOne } from '../check/kept.mjs';
import { actWords, nearestOffers, offerNamed } from '../check/offers.mjs';
import { Table } from '../reflex/reflex.mjs';
import { Wakes } from '../wake/wake.mjs';
import { soulDirOf } from '../memory/memory.mjs';
import { clockOf, worldNow } from '../clock/clock.mjs';
import { openCreatorTrace, rowOf } from '../creator/trace.mjs';
import { feederFor } from '../memory/feeder.mjs';
import { OFFER_EVENTS, offerNote } from '../converse/converse.mjs';
import { blockedNext, crewNeeds, isCrew, crewsIn, loadOf, openCrewOffers, placer, workLines } from '../carry/carry.mjs';
import { MEMBER_EVENTS, doingLines, memberNotes, nameIn, shownEvent, slotsCard } from '../together/members.mjs';
import { busyIn, crewLoad, memberNext, openNear, toJoinLines, wantedNear } from '../together/join.mjs';
import { assemblyLook, holderLines, placeLine } from '../together/assembly.mjs';
import { due, onEvent as dueOnEvent, readSchedule, removeEntry, shown as shownEntry } from '../schedule/schedule.mjs';
import { calendarItems, calendarOf, itemStarts, markKey, nextWorldTime, realDeadline, worldDue } from '../schedule/world.mjs';
import { planFile } from '../schedule/plan.mjs';
import { planRunner } from '../schedule/plan-run.mjs';
import { filterAnswer, filterChanged } from '../schedule/filter.mjs';
import { activitiesServed, refreshEntries, refreshKindsText } from '../pair/pair.mjs';
import { answerParts, readableDetail } from './refusal.mjs';
import { reconnectWait } from './reconnect.mjs';
import { actsOf, formOf, ID, keyAnswered, keyed, KEYED, keyOk, repeatsFor, sendIntent, standsFromSeat, towardOf, bind as bindIntents } from './intents.mjs';
import { creatorOp, EDIT_WITHIN, worldNowOrReal, bind as bindCreator } from './ops-creator.mjs';
import { onPrayerText, prayerOp, bind as bindPrayers } from './ops-prayers.mjs';
import { historyAnswer, inspect, suggestionFor, thingOf, bind as bindInspect } from './ops-inspect.mjs';
import { calendar, bind as bindCalendar } from './ops-calendar.mjs';
import { converse, give, joinActivity, bind as bindTogether } from './ops-together.mjs';
import { carry, bind as bindCarry } from './ops-carry.mjs';
import { CopySaver, identityOf, loadInto, readSaved, setAside } from './saved-copy.mjs';
export { nowLine } from './ops-prayers.mjs';

// gatewayd's `REPLACED`: another client of this Soul signed in, and this socket was let go; or, asked only if free, a
// live socket holds the Soul. While replaced, the daemon asks whether the Soul is free this often.
const REPLACED = 4001;
// The gateway let this socket go for a full queue (#4979): 1013 with the reason `agent.behind`. It signs in again at once.
const BEHIND = 1013, AGENT_BEHIND = 'agent.behind';
const REPLACED_RETRY_MS = Number(process.env.SOULS_REPLACED_RETRY_MS) || 5 * 60_000;
// A socket not signed in by then is given up and another started: one whose upgrade answer was lost can otherwise
// stay connecting for good, firing neither open nor close (seen with Node 22's WebSocket).
const SIGN_IN_WITHIN = 5000;
const EVENTS_KEPT = 1000;

const arg = (name) => { const k = process.argv.indexOf(name); return k > 0 ? process.argv[k + 1] : undefined; };
const home = arg('--home'), soul = arg('--soul'), pkg = arg('--pkg');
if (!home || !soul || !pkg) {
  process.stderr.write('usage: daemon.mjs --home <.souls> --soul <id> --pkg <replica pkg>\n');
  process.exit(2);
}

const rt = runtimeOf(home, soul);
// Set by `stop` once its last write is done: nothing writes into the Soul's home after it, so `stop`'s answer means
// the home can be removed at once (`souls retire`, a test's teardown). Every writer below checks it.
let ended = false;
const log = (line) => ended || appendFileSync(rt.log, `${new Date().toISOString()} ${line}\n`, { mode: 0o600 });

// --- One per Soul ---------------------------------------------------------------------------------------------
function alive(pid) { try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; } }
function takeLock() {
  for (let tries = 0; tries < 2; tries++) {
    try {
      const fd = openSync(rt.lock, 'wx', 0o600);
      writeSync(fd, JSON.stringify({ pid: process.pid, soul }) + '\n');
      closeSync(fd);
      return;
    } catch (e) {
      if (e.code !== 'EEXIST') throw e;
      let held = {};
      // A lock just created is written a moment later: read again before calling it a dead process's (#4700: two
      // first commands at once started two daemons, and the second ended on the socket the first listened on).
      for (let k = 0; k < 20 && !Number.isSafeInteger(held.pid); k++) {
        try { held = JSON.parse(readFileSync(rt.lock, 'utf8')); } catch { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 25); }
      }
      if (Number.isSafeInteger(held.pid) && held.pid !== process.pid && alive(held.pid)) {
        process.stderr.write(`daemon-already-running: ${soul} has a daemon, pid ${held.pid}\n`);
        process.exit(3);
      }
      rmSync(rt.lock, { force: true }); // left by a process that ended
    }
  }
  process.stderr.write(`daemon-already-running: ${soul}'s lock could not be taken\n`);
  process.exit(3);
}
takeLock();
// The owner's quit marker ends with this start: Away never starts a quit daemon, so whoever started it is the owner.
rmSync(rt.quit, { force: true });
const releaseLock = () => {
  try { if (JSON.parse(readFileSync(rt.lock, 'utf8')).pid === process.pid) rmSync(rt.lock); } catch { /* gone */ }
  rmSync(rt.socket, { force: true });
};

// --- The seat and the library -----------------------------------------------------------------------------------
let seat;
try {
  seat = readSeat(home, soul);
} catch (e) {
  log(`not started: ${e.code ?? e.message}`);
  releaseLock();
  process.exit(4);
}
const wire = await import(pathToFileURL(join(pkg, 'replica.js')).href);
wire.initSync({ module: readFileSync(join(pkg, 'replica_bg.wasm')) });
const hex = (b) => Buffer.from(b).toString('hex');
const unhex = (s) => new Uint8Array(Buffer.from(s, 'hex'));
const scope = unhex(seat.grant.scope);
// #5893: the client this daemon runs, by its own folder: `daemons` lists it, and Away restarts one older than its own.
const CLIENT = clientOf(fileURLToPath(import.meta.url));

// --- State on disk: the cursor and the sequences ------------------------------------------------------------------
// #4978: `foreign`, the ranges of sequences another client of this Soul numbered (`[from, to]`, the newest last), whose
// answers are not this client's; `alias`, an own intent sent under a later sequence than the one its agent was told.
const state = { cursor: null, sequence: 0, unanswered: [], foreign: [], alias: {}, ...(existsSync(rt.state) ? JSON.parse(readFileSync(rt.state, 'utf8')) : {}) };
// #4978: a Soul's acts held when the daemon last stopped were never sent, and the other client may number into them.
if (seat.grant.actor !== 'creator' && state.sent !== undefined && state.sequence > state.sent) {
  state.foreign.push([state.sent + 1, state.sequence]);
  state.sent = state.sequence;
}
const save = () => { if (ended) return; writeFileSync(`${rt.state}.tmp`, JSON.stringify(state) + '\n', { mode: 0o600 }); renameSync(`${rt.state}.tmp`, rt.state); };
const queued = []; // intents made while no socket was signed in, not yet sent
const events = []; // what happened since the last read
const heardSince = []; // what this Soul heard since its last turn (a look or a wait), for the brief (C6)
const HEARD_KEPT = 50, HEARING_BUDGET = 8000; // bytes a world second the view stream may use
const counts = { sent: 0, answered: 0, connects: 0, resumed: 0, cannotResume: 0, drops: 0, entries: 0, follows: 0, foreign: 0, build: null };
// Bounded transport diagnostics: item kinds only, never tokens, words or encoded frames.
const viewKinds = [];
let viewGrants = 0;
const reflexes = new Table(soul); // R9: onEvent(event, now) per named event, from the stream (R9b)
const wakes = new Wakes(soul, { nameOf: () => givenName(), saved: state.wake, home }); // K29: the home's one turn budget. R13 (a `called` rule reads the name, T6 of #5269): its budget's deliveries are kept on disk, so a restart never resets them
const wakeState = () => JSON.stringify([wakes.snapshot(), reflexes.rules, reflexes.next]);
const saveWakes = () => { state.wake = wakes.snapshot(); state.reflex = { rules: reflexes.rules, next: reflexes.next }; wakesWritten = wakeState(); save(); };
if (state.reflex) Object.assign(reflexes, state.reflex);
let wakesWritten = wakeState(); // the wakes and reflexes as last written: an answer that changed neither writes nothing
const saveWakesIfChanged = () => { if (wakeState() !== wakesWritten) saveWakes(); };
const requestAuthority = new AsyncLocalStorage();
const inbox = new KeptInbox({ state, save: saveWakes, wake: inboxIds => {
  wakes.merge([{ rule: 'kept-inbox', why: 'Review kept words or inbox coverage', at: Date.now(), count: 1,
    inboxIds, priority: 'people', untrusted: true }]);
} });
/** The owner's `look` names the kept inbox only when it holds words or losses, and only by count: `pending` carries it. */
const inboxNews = () => {
  const v = inbox.view();
  const lost = Object.values(v.losses).some(Boolean) || Object.values(v.localLosses).some(Boolean) || v.lossReports.length > 0;
  return v.items.length || lost ? { inbox: { kept: v.items.length, lost, read: 'pending' } } : {};
};
// The owner's look keeps its brief under BRIEF_MOST with the answer's client clock (and inbox count) in it.
const CLOCK_BYTES = Buffer.byteLength(`,"clientNowUtc":"${new Date(0).toISOString()}"`);
const awayControl = new Away({ state, wakes, save: saveWakes, inbox, mail: () => [...mail.values()], barrier: () => {
  try { return JSON.parse(readFileSync(join(home, 'away', 'state.json'), 'utf8')); }
  catch (e) { if (e.code === 'ENOENT') return null; return { enabled: false, generation: null }; }
} });
const handWakes = () => requestAuthority.getStore() ? awayControl.brief(requestAuthority.getStore()).wakes
  : awayControl.ownerWakes();
const mail = new Map(); // R13: the owner's open messages given to this daemon, by id
const serving = new Map(); // sequence → the message its act serves
const replacedBy = new Map(); // #5670: a serving act → the agent's newer move that replaced it (served.mjs)
const endedOf = new Map(); // #5920: the latest own acts' ends, {kind, reason}: a replacer's end may come before the one it replaced
const mailGot = new Map(); // #5670: a message → when this daemon was given it (ms, this machine's clock)
const replyOf = new Map(); // C15: a message's reply, sent with its close
const closedMail = new Map(); // Q1: messages this daemon closed (id → state), so a later `--for` or `ack` on one is told, not refused
const closedEnds = new Map(); // #5924: the same closes with outcome and time, for one reply after the close (served.mjs)
const closes = []; // closes not yet sent, for the next sign-in
// First-day 27 Nov: the owner's card says "listening" only while a reader (`listen`, `wait`) is open here, and
// "Thinking…" only once the model's turn has a message, not when this daemon was given it. Told to the gateway as
// `{"listening": true|false}` and `{"read": {"id"}}`; it tells the owner's page.
// An agent that loops on `wait` works through what it was handed between readers: it still listens until this long
// after both its last reader closed and its last command (a model's turn can take a minute).
const LISTEN_GAP_MS = 60_000;
let listeners = 0, listeningSaid = false, listenOff = null, readerClosedAt = 0;
const handedMail = new Set(); // ids a reader handed out: read once the model's turn sends a command
const readMail = new Set(); // ids the model's turn has (read)
const toldRead = new Set(); // of those, the ids told on this sign-in
function sayListening() {
  const on = listeners > 0 || listenOff !== null; // within the grace after a reader, still listening (a reconnect too)
  if (on === listeningSaid || !ws || !signedIn) return;
  listeningSaid = on;
  ws.send(JSON.stringify({ listening: on }));
}
function readerOpened() { listeners++; clearTimeout(listenOff); listenOff = null; sayListening(); }
function listenGap() {
  clearTimeout(listenOff);
  const left = Math.max(readerClosedAt, lastCommand) + LISTEN_GAP_MS - Date.now();
  if (listeners > 0 || left <= 0) { listenOff = null; sayListening(); return; }
  listenOff = setTimeout(listenGap, left);
  listenOff.unref?.();
}
function readerClosed() {
  listeners = Math.max(listeners - 1, 0);
  readerClosedAt = Date.now();
  listenGap();
}
/** Reads are told to the gateway as soon as the socket is signed in; one made while it is not waits for the next. */
function tellRead() {
  if (!ws || !signedIn) return;
  for (const id of readMail) {
    if (toldRead.has(id)) continue;
    toldRead.add(id);
    ws.send(JSON.stringify({ read: { id } }));
  }
}
function markRead(ids) {
  for (const id of ids) {
    handedMail.delete(id);
    if (mail.has(id)) readMail.add(id);
  }
  tellRead();
}
const copy = new wire.Copy(); // its scope, by hash (R5b)
// A sync whose socket received nothing for this long is given up and the socket started again (`awaitAnswer`): it is
// per answer, not per sync, as an Eden-sized scope (10,000 records, 64 a request) is about 160 requests (#3424).
const SYNC_WITHIN = 10_000, SYNCS_KEPT = 8;
// N12: records requests a sync keeps in flight. One at a time, Eden's first sync was about 156 round trips (22 s at
// soul.game's 140 ms); with 16 out, the rounds overlap. 16 of the largest (64 hashes, about 2.6 KB charged each) is
// 42 KB of the gateway's 64 KiB per agent (`world_link::SYNCS_MOST`), with room for public names beside them; the
// gateway keeps 2 of them in the world's sync line (`SYNC_TURN`) and the rest in order.
const SYNC_WINDOW = 16;
// A subscription not granted by then no longer holds the follow back (a gateway that sends no grant).
const GRANT_WITHIN = 2_000;
const syncs = []; // the last syncs: kind, time and R5's counts
let syncing = null, asked = 0; // the sync under way: its request's number, step, kind and start
const publicNames = publicNameHydration(copy, () => ++asked, () => signedIn ? ws : null);
let wakers = []; // `wait`s waiting for something addressed to this Soul
// #5921: the open `stream`s (by the id each CLI stream gives itself): when it started, when it last read, the presence
// session it holds. `stream stop` ends every one (a new generation) and wakes their reads.
const streams = new Map(), STREAM_SEEN_MS = 90_000;
let streamGen = 0, streamStops = [];
const actFor = new Map(); // #5921: an act of the agent's → the message it was sent for (`act-end` lines), newest kept
function sentFor(sequence, id) { actFor.set(sequence, id); if (actFor.size > 200) actFor.delete(actFor.keys().next().value); }
const lineCtx = () => ({ name: givenName(), forOf: (s) => actFor.get(s), closed: (id) => closedMail.get(id) ?? null });
/** #5921: the lines of the events after `since` that a stream of `kinds` prints, each with its event number. */
function streamLines(since, kinds) {
  const ctx = lineCtx();
  return logged.filter((e) => e.n > since).flatMap((e) => { const l = lineOf(e, ctx); return l && kinds.has(l.kind) ? [{ ...l, n: e.n }] : []; });
}
// K25 (#6076): the queue `next` hands from, saved with the Soul's state (next-queue.mjs). The newest `next` listener
// wins: an older one still waiting ends at its read (`superseded`). A delivery keeps the owner's presence for its turn.
const nextQueue = new NextQueue(state.next);
const saveNext = () => { state.next = nextQueue.snapshot(); save(); };
const NEXT_PRESENCE = 'next-listener', NEXT_LEASE_MS = 60_000, NEXT_KEEP_MS = 600_000;
let nextListener = null, nextStops = [], nextSince = 0;
const nextReads = new Set(); // the connections of the `next` reads open now (one whose caller died is not waiting)
/** An event that needs a turn (an owner's message, an act's end while its message is open, an invitation, a name
 *  called) is queued for `next`, so a run that starts later still has it. */
function queueForNext(e) {
  const l = lineOf(e, lineCtx());
  if (!l || (l.kind === 'act-end' && l.closed !== null)) return;
  if (nextQueue.add(l)) saveNext();
}
/** The queue's view of this daemon's messages: which are open here, and which an act serves. */
const queueOpts = (o) => ({ ...o, open: (m) => mail.has(m), serving: (m) => [...serving.values()].includes(m) });
/** K25: a stream prints an owner's message only once the queue gives it to the stream, so `next` does not hand it too. */
function streamClaims(lines, start) {
  const out = lines.filter((l) => l.kind !== 'mail' || nextQueue.claim(l.id, Date.now(), queueOpts({ via: 'stream', start })));
  if (lines.some((l) => l.kind === 'mail')) saveNext();
  return out;
}
/** #5921: `status`'s `listener`: the streams that read within the last 90 s, the owner's presence, their answer. */
function listenerOf() {
  const now = Date.now(), live = [...streams.values()].filter((s) => now - s.seen < STREAM_SEEN_MS && s.gen === streamGen);
  // K25: a `next` listener is attached while it waits and through the turn its delivery caused (its presence).
  const nextOn = awayControl.data.presence[NEXT_PRESENCE] > now;
  return { streams: live.length, presence: awayControl.present() ? 'held' : 'none',
    since: live.length ? new Date(Math.min(...live.map((s) => s.at))).toISOString() : null, answer: listeningOf(soulDirOf(home, soul))?.answer ?? null,
    ...(nextOn ? { next: { since: new Date(nextSince).toISOString(), waiting: [...nextReads].some((c) => !c?.destroyed) } } : {}) };
}
const note = (e) => {
  events.push(e);
  if (events.length > EVENTS_KEPT) events.shift();
  // #3705 (today's `events --since`): every event, numbered, kept for reading again; a read takes nothing.
  if (e.kind !== 'synced') { logged.push({ n: ++eventN, ...e }); if (logged.length > LOGGED_KEPT) logged.shift(); }
  if (e.kind === 'answer' && e.sequence !== null) { receiptAnswered(e); plans.answered(e); }
  if (e.kind === 'mail') plans.owner(); // K28: the owner's word comes before the plan
  if (e.kind !== 'synced') queueForNext(e);
  if (e.kind !== 'synced') for (const w of wakers.splice(0)) w();
};
// #3705: the events since this daemon started, numbered (`n`, the cursor `events --since` takes), the newest kept.
const logged = [], LOGGED_KEPT = 500;
let eventN = 0;
// #3705 (today's `receipt`): each intent this daemon sent, by sequence, with every answer it had, the newest kept;
// and the acts still going, newest last, that `stop` ends (an order stays until cancelled).
const receipts = new Map(), RECEIPTS_KEPT = 200, going = [], entriesAt = new Map();
const ANSWER_NAMES = ['', 'receipt', 'refused', 'accepted', 'resolved', 'unread'];
const ORDERS = new Set(['souls:hold', 'souls:follow', 'souls:queue']);
function receiptSent(sequence, ranked, { target, replaces, words }) {
  receipts.set(sequence, { sequence, verbs: ranked, ...(target ? { target: String(target) } : {}), ...(replaces !== undefined ? { replaces } : {}), sentAt: new Date().toISOString(), answers: [] });
  entriesAt.set(sequence, entrySeq); // 0.133: the newest entry seen when it went; its own entries come after it
  if (receipts.size > RECEIPTS_KEPT) { const old = receipts.keys().next().value; receipts.delete(old); entriesAt.delete(old); }
  if (words === undefined && ranked[0] !== 'souls:cancel') going.push(sequence);
}
function receiptAnswered(e) {
  const r = receipts.get(e.sequence);
  // An accepted act the world gave a deadline (a form's run, a walk): when it ends at the latest, by this machine's clock.
  const at = new Date();
  const ends = e.left_ms !== undefined ? { ends_by: new Date(at.getTime() + e.left_ms).toISOString(), left_s: Math.round(e.left_ms / 1000) } : {};
  if (r) r.answers.push({ answer: ANSWER_NAMES[e.answer] ?? String(e.answer), ...(e.reason ? { reason: e.reason } : {}), ...(e.detail ? { detail: e.detail } : {}), ...(e.version ? { version: e.version } : {}), ...ends, at: at.toISOString() });
  // #5377: a carry stopped by what its load met: the first clear point the world named, for the take's next (`nextStep`)
  const blocked = r && e.reason === 'souls:carry-blocked' ? blockedNext(e.detail) : null;
  if (blocked?.via.length) { state.vias = Object.fromEntries([...Object.entries(state.vias ?? {}), [blocked.crew, blocked.via[0]]].slice(-8)); save(); }
  const order = r && ORDERS.has(r.verbs[0]) && e.answer === 1;
  // R5: an act of this Soul's that ends (not words, not a progress answer) is the client's `client:act-ended`, which a
  // wake rule (`wake add act-ended`) or a reflex can match: field 1 its sequence, 2 how it ended, 3 the reason.
  if (e.answer !== 3 && !order && going.includes(e.sequence)) {
    // The client's own word, so no actor: a rule never matches what its own Soul caused (`match.mjs`).
    fire({ name: ACT_ENDED, fields: { 1: e.sequence, 2: ANSWER_NAMES[e.answer] ?? String(e.answer), ...(e.reason ? { 3: e.reason } : {}) }, actor: null, toMe: true, sequence: `act-${e.sequence}` });
  }
  if (e.answer !== 3 && !order) { const k = going.indexOf(e.sequence); if (k >= 0) going.splice(k, 1); }
  // A cancel's receipt: what it named has ended.
  if (r?.replaces !== undefined && e.answer === 1) { const k = going.indexOf(r.replaces); if (k >= 0) going.splice(k, 1); }
}
let copyVersion = null, shown = new Map(); // the copy's version, and the rows the last answer saw
let shownVersion = null; // the version the last answer showed the model: an intent's basis (R8)
let stopped = 0; // acts stopped locally, for the trace
// R10: on the steady clock, when the copy was last confirmed current, when its version last changed, and since when
// (and why) it has not been known current; null while it is.
const startedAt = performance.now();
let confirmedAt = null, changedAt = null, cutAt = startedAt, cutWhy = 'not-connected';
// K08: a copy loaded from disk (K07) is as old as its last confirmation before the stop (`heldSince`, steady clock), and
// its gap says `loaded` until the world first confirms it (`gapWhy`).
let heldSince = startedAt, loadedCopy = false;
const gapWhy = () => (loadedCopy && confirmedAt === null && cutWhy !== 'replaced' ? 'loaded' : cutWhy);
/** When a copy found not current at `t` stopped being known current: no later than FRESH_MS past its last confirmation,
 *  where a read's answer already counted its gap from (`unconfirmed`), so the gap a later answer gives only grows. */
const cutSince = (t) => (confirmedAt === null ? t : Math.min(t, confirmedAt + FRESH_MS));
let laggingAt = null; // when the socket, frames still arriving, was found behind on a sync's answer (#4979)
// A link found behind: until a whole sync is answered within SYNC_WITHIN again, a socket on it is given up only after
// SLOW_QUIET with nothing received (#4979), not SYNC_WITHIN (#4980's bound on a link that kept up).
let slowLink = false;
const SLOW_QUIET = 60_000;
// A frame heard within this of a sync's start was on its way before an answer could be late, as on any link: it shows
// the socket was alive when it asked, not that frames still arrive ahead of a late answer (`awaitAnswer`).
const IN_FLIGHT = 1_000;
const traceFile = openTrace(rt.dir);
const trace = { ...traceFile, write: (record) => ended || traceFile.write(record) };
// A creator's recent commands, refused or not (`souls-god trace`): kept on disk beside the state, so a restart keeps them.
const creatorTrace = seat.grant.actor === 'creator' ? openCreatorTrace(rt.dir) : null;
const UNTRACED = new Set(['trace', 'stats', 'pending', 'status', 'stop']);
const rankedOf = new Map(); // sequence → how many verbs it ranked, until answered
const editsWaiting = new Map(); // G7: an edit's sequence → what its answer is handed to
const movesOf = new Map(); // sequence → its move's form (C14), until answered: a receipt says whether the body sits
const joinsOf = new Set(); // own join sequences: only a successful receipt requests a post-birth copy

// --- The socket to the gateway ------------------------------------------------------------------------------------
let ws = null, signedIn = false, attempt = 0, refusals = 0, stopping = false, since = Date.now(), signedInAt = 0;
let replacedAt = null; // when another client of this Soul took it, while this daemon waits for its next command
let retryTimer = null, gaveUpAt = -Infinity; // the next sign-in (or ask whether the Soul is free); a sign-in given up
let lostAt = null; // #4977: when a signed-in socket was lost, until the next is current

let sentAt = -Infinity; // when an intent last went, on the steady clock
function send(bytes, sequence, ranked, world = sequence) {
  sentAt = performance.now();
  // #4978: what went on this socket and is unanswered, for a replaced one's refusals; the newest handed to a socket.
  ws.sent = (ws.sent ?? []).filter((x) => state.unanswered.includes(x.sequence));
  ws.sent.push({ world, sequence });
  state.sent = Math.max(state.sent ?? 0, world);
  // Written down before it goes, so neither a drop nor a restart sends it again.
  state.unanswered.push(sequence);
  save();
  counts.sent++;
  rankedOf.set(sequence, ranked);
  trace.write({ k: 'send', seq: sequence, ranked });
  ws.send(bytes);
}

// --- #4978: one numbering for every client of this Soul -----------------------------------------------------------
// Two clients of one Soul (its token in two homes) take turns holding it, and the world numbers its intents once: a
// second intent under a sequence it has seen is a repeat of the first, answered with the first's answer. The gateway
// tells each sign-in the newest sequence sent for the Soul; a client that took it from another numbers after that.

/** Whether `sequence` is one another client of this Soul numbered. */
const foreign = (sequence) => state.foreign.some(([from, to]) => sequence >= from && sequence <= to);
/** A sequence this client numbered and the world never took (refused before it, by name): the other client may take
 *  it, so an answer under it is not this client's. */
function lent(sequence) {
  state.foreign.push([sequence, sequence]);
  if (state.foreign.length > 64) state.foreign.shift();
}

/**
 * Signed in, told the newest sequence sent for this Soul (by whichever client): if another client numbered past this
 * one's, the range between is its, and the acts held for this sign-in go under sequences after it. Their agents keep
 * the sequences they were told: the answers come under those.
 */
function numberAfter(newest) {
  const own = state.sent ?? state.sequence - queued.length; // the newest this client handed to a socket
  if (!Number.isSafeInteger(newest) || newest <= own) return;
  state.foreign.push([own + 1, newest]);
  if (state.foreign.length > 64) state.foreign.shift();
  let next = newest;
  for (const q of queued) {
    next++;
    if (q.world !== undefined) delete state.alias[String(q.world)]; // numbered after an earlier sign-in that dropped
    q.bytes = q.build(next);
    q.world = next;
    state.alias[String(next)] = q.sequence;
  }
  state.sequence = next;
  log(`another client of this Soul numbered up to ${newest}: this one's acts go on from ${newest + 1}`);
  save();
}

/** An own intent that never reached the world (sent or to go under `world`), refused here by name, as the gateway's
 *  refusal of it would be. */
function refusedHere(sequence, reason, world) {
  lent(world);
  if (state.alias[world] !== undefined) delete state.alias[world];
  const k = state.unanswered.indexOf(sequence);
  if (k >= 0) { state.unanswered.splice(k, 1); counts.answered++; }
  trace.write({ k: 'answer', seq: sequence, cause: causeOf(2, reason, rankedOf.get(sequence)), achieved: false });
  rankedOf.delete(sequence); movesOf.delete(sequence); joinsOf.delete(sequence);
  if (serving.has(sequence)) closeMail(serving.get(sequence), 'failed', reason);
  save();
  const answered = { kind: 'answer', sequence, version: null, answer: 2, reason };
  note(answered);
  keyAnswered(answered);
  editsWaiting.get(sequence)?.(answered);
}

/** The agents' socket's frame limit (`replica` `intent_limits.txt`); a creator's larger edit goes by `sendBulk`. */
const INTENT_MOST = 4096;

/** A creator's bulk edit (#3695) by the gateway's `POST /v2/creator-edit`: null when it was taken (its answer comes on
 *  the socket), else the refusal's name. Its bytes are never logged. */
/** #3697: a creator's upload, by the gateway's `POST /v2/creator-upload`: G6's check in a child process, metadata
 *  stripped, the hold point. The answer `{hash, state: allowed|held}` or the refusal; the token never leaves here. */
async function upload(req) {
  if (seat.grant.actor !== 'creator') return { ok: false, code: 'upload.not-the-creator', detail: 'this home holds a Soul\'s token, not a creator\'s' };
  let body;
  try { body = readFileSync(String(req.path ?? '')); } catch (e) { return { ok: false, code: 'file-unreadable', detail: `${req.path}: ${e.code ?? e.message}` }; }
  const u = new URL(seat.gateway);
  u.protocol = u.protocol === 'wss:' ? 'https:' : u.protocol === 'ws:' ? 'http:' : u.protocol;
  const base = u.pathname.replace(/\/v2\/ws$/, '');
  u.pathname = `${base}/v2/creator-upload`;
  u.search = ''; u.hash = '';
  try {
    const r = await fetch(u, { method: 'POST', headers: { authorization: `Bearer ${seat.token}`, 'content-type': 'application/octet-stream' }, body, signal: AbortSignal.timeout(30_000) });
    let a = {};
    try { a = await r.json(); } catch { /* not JSON */ }
    if (r.status !== 200) return { ok: false, code: a.refused ?? `upload.http-${r.status}`, ...(a.detail ? { detail: a.detail } : {}) };
    u.pathname = `${base}/v2/uploads/${a.hash}`;
    return { ok: true, ...a, ...(a.state === 'allowed' ? { url: u.href } : {}) };
  } catch {
    return { ok: false, code: 'upload.unreachable', detail: 'the gateway did not answer' };
  }
}

async function sendBulk(bytes, sequence) {
  state.unanswered.push(sequence);
  save();
  counts.sent++;
  trace.write({ k: 'send', seq: sequence, ranked: 1, bulk: bytes.length });
  const u = new URL(seat.gateway);
  u.protocol = u.protocol === 'wss:' ? 'https:' : u.protocol === 'ws:' ? 'http:' : u.protocol;
  u.pathname = u.pathname.replace(/\/v2\/ws$/, '') + '/v2/creator-edit';
  u.search = ''; u.hash = '';
  try {
    const r = await fetch(u, { method: 'POST', headers: { authorization: `Bearer ${seat.token}`, 'content-type': 'application/cbor' }, body: bytes, signal: AbortSignal.timeout(EDIT_WITHIN) });
    if (r.status === 202) return null;
    let code = `edit.bulk-${r.status}`;
    try { code = (await r.json()).refused ?? code; } catch { /* not JSON */ }
    return code;
  } catch {
    return 'edit.bulk-unreachable';
  }
}

/** Signed in and current: intents go now, and (once a socket) the subscription to what this Soul hears (C6). */
function current() {
  if (!signedIn) { signedInAt = Date.now(); listeningSaid = false; toldRead.clear(); } // a new sign-in knows nothing yet
  signedIn = true;
  sayListening();
  tellRead();
  // #4977: a `wait` under way is told the connection is back, and how long it was gone.
  if (lostAt !== null) {
    const gap = Date.now() - lostAt;
    lostAt = null;
    note({ kind: 'reconnected', gap_ms: gap, say: `The client is connected to the world again after ${Math.round(gap / 100) / 10} s; acts held meanwhile go now.` });
  }
  attempt = refusals = 0;
  while (closes.length > 0 && signedIn) ws.send(closes.shift());
  hearing();
  while (queued.length > 0 && signedIn) {
    const q = queued.shift();
    try { awayControl.authorize(q.authority, q.automatic); send(q.bytes, q.sequence, q.ranked, q.world); awayControl.sent(q.authority, q.sequence, q.verbs); }
    catch (e) { refusedHere(q.sequence, e.code, q.world ?? q.sequence); }
  }
  follow();
  scheduleWorld();
}

/** Follow this principal's current body; the world alone resolves private audience authority. */
function hearing() {
  if (!ws || !signedIn) return;
  const body = [...rowsOf(copy).values()].find((r) => r.soul === ME)?.id ?? ME;
  if (ws.hearing === body) return;
  const [s, n] = body.split('-');
  ws.send(wire.wireSubscribe(unhex(s), BigInt(n), BigInt(HEARING_BUDGET)));
  ws.hearing = body;
  // A socket's first subscription: items reach it only once the world's view tier has it, which its grant says, and a
  // change before that comes in no item. So the copy's follow waits for the grant, and the grant brings one. (A later
  // subscription replaces one already granted, whose items flow meanwhile.)
  if (ws.granted) return;
  const sock = ws;
  clearTimeout(sock.granting);
  sock.granting = setTimeout(() => { if (ws === sock) granted(); }, GRANT_WITHIN);
}

/** The socket's first hearing is granted (or refused, or its grant is overdue): the copy follows, from after it. */
function granted() {
  if (!ws || ws.granted) return;
  ws.granted = true;
  clearTimeout(ws.granting);
  ws.granting = null;
  followWanted = true;
  follow();
}

/**
 * R9b: the copy brought current by hash once an entry changed the world near it, or after a drop (the items missed
 * while away are not replayed). One at a time: entries that arrive during a sync ask for one more after it.
 * #1960: `owed` is the newest version a receipt of this Soul's or an entry named since sign-in; a follow that ends
 * behind it (the world answered from a seal before that tick) follows again FOLLOW_AGAIN_MS later (`followsAgain`).
 */
let followWanted = false;
let owed = 0, again = 0, againTimer = null;
// The newest version this Soul's own receipts named since sign-in: an answer after its own write waits for it.
let ownOwed = 0;
// A refresh's waiters (an answer bringing the copy current) when it ended behind `owed`: handed to the follow again,
// so an answer after this Soul's own write or edit shows it, not the seal before it.
let carried = [];
const owe = (sequence) => { if (sequence > owed) { owed = sequence; again = 0; } };
function follow() {
  if (!followWanted || syncing || !ws || !signedIn || ws.granting) return;
  followWanted = false;
  counts.follows++;
  startSync(ws, 'follow');
}

/** R13: a text frame, the mailbox's: a message for this Soul, noted once. */
function onText(text, sock) {
  let f;
  try { f = JSON.parse(text); } catch { return; }
  if (f.inbox) {
    // #5864: the gateway's word on this Soul's bell rides in the inbox frame; kept with the next durable save.
    if ('bell' in f.inbox) state.bell = bellOf(f.inbox.bell);
    try {
      if (inbox.receive(f.inbox, ack => sock.send(JSON.stringify(ack)))) for (const w of wakers.splice(0)) w();
    } catch { log('inbox durable save or acknowledgment failed; frame remains replayable'); }
    return;
  }
  // #5864: the gateway's answer to this client's own bell change, on this socket alone.
  if (f.bellAnswer) { for (const w of [...bellWaiters]) w(f.bellAnswer); return; }
  if (onPrayerText(f)) return;
  // #4978: another client took the Soul; the gateway read this socket's intents up to `read`. One sent after never
  // reached the world: refused here by name, as the gateway refuses one it reads then.
  if (Number.isSafeInteger(f.replaced?.read)) {
    for (const x of sock.sent ?? []) if (x.world > f.replaced.read && state.unanswered.includes(x.sequence)) refusedHere(x.sequence, 'agent.replaced', x.world);
    return;
  }
  const m = f.mail;
  if (!m || typeof m.id !== 'string') return;
  if (mail.has(m.id)) {
    // given again (a new sign-in): the gateway forgot it was read, so it is told again
    if (readMail.has(m.id)) { toldRead.delete(m.id); tellRead(); }
    return;
  }
  mail.set(m.id, m);
  mailGot.set(m.id, Date.now());
  log(`message ${m.id}`); // never its words
  note({ kind: 'mail', id: m.id, text: String(m.text), at: m.at });
}

/**
 * R13: the message `id` closed with its act's outcome, now or at the next sign-in. A reply (C15) rides on the close:
 * the directory reads only id, state and outcome, and the gateway passes the close to the owner's page as it is.
 */
function closeMail(id, state, outcome) {
  const reply = replyOf.get(id);
  const line = JSON.stringify({ close: { id, state, outcome, ...(reply ? { reply } : {}) } });
  mail.delete(id);
  handedMail.delete(id);
  readMail.delete(id);
  toldRead.delete(id);
  replyOf.delete(id);
  closedMail.set(id, state);
  if (closedMail.size > 200) closedMail.delete(closedMail.keys().next().value);
  if (nextQueue.closed(id)) saveNext(); // K25: closed once, never handed again
  keepEnd(closedEnds, id, state, outcome, Boolean(reply), Date.now()); // #5924: for one reply after the close
  for (const [s, m] of serving) if (m === id) { serving.delete(s); replacedBy.delete(s); } // closed once: a later answer closes nothing
  mailGot.delete(id);
  log(`message ${id} closed ${state} (${outcome})`);
  if (ws && signedIn) ws.send(line); else closes.push(line);
}

/** Compare and descend through the gateway (R5b): the scope's hashes, then the records not held, level by level. */
function startSync(sock, kind) {
  // settledAt: once what was on its way when the sync began has been heard (`awaitAnswer`).
  syncing = { n: ++asked, step: 'hashes', out: new Map(), kind, t0: performance.now(), settledAt: Infinity, version: null, waiters: carried.splice(0) };
  forgetTaken(copy); // records an earlier sync took and never finished
  if (cutAt !== null && cutWhy !== 'behind') cutWhy = 'syncing'; // #4979: behind says why until it is current
  awaitAnswer(sock);
  sock.send(wire.wireSyncScope(BigInt(syncing.n)));
}

/**
 * The sync's next answer is due within SYNC_WITHIN of the last frame the socket received, not of the ask (#4979): a
 * socket whose frames keep arriving is alive, only behind (a link slower than what the world sends, the speech it
 * hears included, which is never dropped), and says so (`gap.why` `behind`) instead of reconnecting in a loop, where
 * each new socket fell behind again. One that received nothing for SYNC_WITHIN is given up at once (#4980); frames
 * heard as the sync began (within IN_FLIGHT of it) were on their way already and do not show it behind.
 */
function awaitAnswer(sock) {
  clearTimeout(syncing.timer);
  const mine = syncing;
  const due = () => {
    if (!syncing) return;
    // On a link found slow a single frame can take longer than SYNC_WITHIN to arrive whole (a sync's records at 512
    // B/s), so silence counts only past SLOW_QUIET there; a new socket on it would only start that backlog again.
    const quiet = performance.now() - sock.heardAt, bound = slowLink ? SLOW_QUIET : SYNC_WITHIN;
    if (quiet >= bound) { sock.giveUp('sync: no answer; reconnecting'); return; }
    // Found behind by a frame heard after the sync settled, an answer still to come: its answers come late, or wait
    // behind other frames. A frame heard before that is no such sign: a network that stalled just after the ask was
    // found slow by it, and the dead socket kept for SLOW_QUIET with acts written into it (#4980, a daemon test's
    // failures in CI). Not found behind, the socket is looked at again once it has been silent for SYNC_WITHIN.
    if (laggingAt === null && (slowLink || sock.heardAt > syncing.settledAt)) {
      laggingAt = performance.now();
      slowLink = true;
      cutAt ??= cutSince(laggingAt);
      cutWhy = 'behind';
      log('sync: no answer yet while frames still arrive; behind, not reconnecting');
    }
    syncing.timer = setTimeout(due, Math.min(bound - quiet, SYNC_WITHIN));
  };
  if (mine.settledAt !== Infinity) { mine.timer = setTimeout(due, SYNC_WITHIN); return; }
  // Settled: IN_FLIGHT after the sync began, and once what had arrived by then was read (the immediate runs after that
  // turn's reads, so frames a busy daemon had not yet read are not taken for later ones). The sync's own answers
  // count: on a link that keeps up each is there at once; on #4979's link (512 B/s) each socket heard its last frame
  // about 2 s after sign-in, then waited over SYNC_WITHIN for one frame, and settling at each ask reconnected in a loop.
  const wait = Math.max(0, mine.t0 + IN_FLIGHT - performance.now());
  mine.timer = setTimeout(() => {
    if (syncing !== mine) return;
    setImmediate(() => { if (syncing === mine) mine.settledAt = performance.now(); });
    mine.timer = setTimeout(due, SYNC_WITHIN - wait);
  }, wait);
}

function syncAnswer(sock, n, refused, bytes) {
  if (publicNames.answer(sock, n, refused, bytes)) return;
  // An answer to a request since given up is not this sync's.
  if (!syncing || (syncing.step === 'hashes' ? n !== syncing.n : !syncing.out.has(n))) return;
  if (refused !== '-') throw new Error(`sync refused: ${refused}`);
  if (syncing.step === 'hashes') { syncing.version = copy.onHashes(bytes); syncing.hashes = bytes; syncing.step = 'records'; }
  else { copy.onRecords(bytes); takeRecords(copy, bytes, syncing.out.get(n)); copySaver.took(syncing.out.get(n), bytes); syncing.out.delete(n); } // decoded a round at a time
  // N12: up to SYNC_WINDOW records requests in flight; what an answer names below is asked for at once.
  while (syncing.out.size < SYNC_WINDOW) {
    const m = ++asked, next = copy.next(BigInt(m));
    if (next.length === 0) break;
    syncing.out.set(m, next);
    sock.send(next);
  }
  if (syncing.out.size > 0) { awaitAnswer(sock); return; } // each answer moves the deadline, not only a send
  const done = { kind: syncing.kind, ms: Math.round(performance.now() - syncing.t0), ...JSON.parse(copy.finish()) };
  // K07: saved off the command path, after a sync that changed the roots (at most once every 30 s)
  const snapshot = done.kind !== 'refresh' && done.kind !== 'follow';
  copySaver.synced({ hashes: syncing.hashes, version: syncing.version, cursor: snapshot ? syncing.version : state.cursor, changed: done.changed > 0, held: done.held, heldBytes: done.heldBytes });
  clearTimeout(syncing.timer);
  const t = performance.now();
  if (syncing.version !== copyVersion) changedAt = t;
  copyVersion = syncing.version;
  confirmedAt = t;
  cutAt = null;
  if (laggingAt !== null) log(`caught up: the sync answered ${Math.round(t - laggingAt)} ms after it was found behind`);
  else if (t - syncing.t0 < SYNC_WITHIN) slowLink = false; // a whole sync in time, never behind: the link keeps up
  laggingAt = null;
  const { waiters } = syncing;
  syncing = null;
  hearing();
  const behind = (done.kind === 'refresh' || done.kind === 'follow') && followsAgain({ at: sequenceOf(copyVersion), owed, again });
  // A waiter is owed the version the newest entry or receipt named when it asked (`need`), not one named since: in a
  // busy world `owed` moves on during every follow, and chasing it held each command until its refresh gave up.
  for (const w of waiters) { if (behind && sequenceOf(copyVersion) < w.need) carried.push(w); else w(true); }
  // A refresh (R7) brings the copy current for an answer, and a follow for an entry (R9b); the stream's cursor stays
  // the last frame it was given.
  if (done.kind === 'refresh' || done.kind === 'follow') {
    scheduleWorld();
    if (behind) {
      again++;
      followWanted = true;
      clearTimeout(againTimer);
      againTimer = setTimeout(() => { againTimer = null; follow(); }, FOLLOW_AGAIN_MS);
    } else follow();
    return;
  }
  state.cursor = copyVersion; // the stream carries on from the version the hashes are at
  state.seen = null; // no frame of it applied: the gateway's default
  save();
  syncs.push(done);
  if (syncs.length > SYNCS_KEPT) syncs.shift();
  log(`synced (${done.kind}): ${done.fetched} of ${done.held} records in ${done.rounds} rounds, ${done.got} B, ${done.ms} ms`);
  note({ ...done, kind: 'synced', sync: done.kind }); // its own kind, which wakes no `wait`; `sync` is snapshot or resync
  firstSynced = true;
  arrive();
  current();
}

/** The name its owner's agent gave this Soul at pairing (`pair --name`) or since (`profile name`), or null. */
function givenName() {
  try { const n = JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')).souls?.[soul]?.name; return typeof n === 'string' && n.trim() ? n.trim() : null; } catch { return null; }
}
const hasBody = () => [...rowsOf(copy).values()].some((r) => r.soul === ME);
let firstSynced = false;

/** A Soul newly paired stands in the world without being told to (C3 births a body only on a Soul's first intent):
 *  once the copy is synced, a Soul seat with no body linked to it in the copy that has never sent an intent sends
 *  `life:join` once, carrying its name, so it is born named. Once only, kept in the state: a Soul that later leaves
 *  (`life:leave`) is not joined again by a restart. With no name yet it waits (`look` says so); a creator's seat has
 *  no body. Called after a sync and on `look` and `status`, so a name given later is joined with at once. */
function arrive() {
  if (!firstSynced || state.arrived || seat.grant.actor === 'creator') return;
  if (state.sequence > 0 || hasBody()) { state.arrived = true; save(); return; } // born by its own first intent, or left
  const name = givenName();
  if (!name) return;
  state.arrived = true;
  state.arrival = sendIntent(['life:join'], { words: name }).sequence;
  log(`arrived: life:join sent as ${JSON.stringify(name)}: the Soul had no body in the world`);
  save();
}

/** Where this Soul stands, in plain words, while it has no body here: null once it stands in the world. */
function arrival() {
  if (seat.grant.actor === 'creator' || hasBody()) return null;
  if (!firstSynced) return { in_world: false, say: 'Approved: your Soul is arriving. The client is getting the world; it stands in it within seconds. Look again.' };
  if (state.arrival && state.sequence === state.arrival) return { in_world: false, say: 'Approved: your Soul is arriving. It was sent into the world and stands there within seconds. Look again.' };
  if (!state.arrived && !givenName()) return { in_world: false, say: 'Your Soul is not in the world yet: it needs a name first. Ask your owner what to call it (or choose one), then run: profile name "<Name>". It arrives at once.' };
  return { in_world: false, say: 'Your Soul is not in the world. Run: act life:join, to come in.' };
}

/** #3760: at each sign-in, the world's kind entries into `<home>/kinds/` (an unchanged world answers 304), and for
 *  its creator the world's kinds text (#1960), which a restart on a new build may change. */
/** #5940: the world page's names for its places (Explore's), read in the background and used as aliases. */
let pageNamesHeld = null;
const pageNames = () => (pageNamesHeld ??= pageNamesOf(seat.gateway, { log }));
const namedRows = (rows) => { pageNames().load().catch(() => {}); return withPageNames(rows, pageNames().now()); };
function refreshKinds() {
  pageNames().load().catch(() => {});
  refreshEntries({ home, world: seat.world, gateway: seat.gateway, token: seat.token })
    .then((r) => { if (r.changed) log(`kinds: ${r.entries} entries from the world, ${r.written} changed`); })
    .catch((e) => log(`kinds: not fetched (${e.code ?? 'unreachable'}: ${String(e.message ?? e).slice(0, 160)})`));
  if (seat.grant.actor !== 'creator') return;
  refreshKindsText({ home, world: seat.world, gateway: seat.gateway, token: seat.token })
    .then((r) => { if (r.changed) log('kinds: the world\'s kinds text'); })
    .catch((e) => log(`kinds text: not fetched (${e.code ?? 'unreachable'})`));
}

function connect() {
  clearTimeout(retryTimer);
  retryTimer = null;
  if (stopping) return; // a retry due while the daemon stops opens nothing
  counts.connects++;
  let step = 'hello', ended = false;
  // Replaced, it asks only if the Soul is free: it never takes the Soul from another client's live socket.
  const free = replacedAt !== null;
  const sock = new WebSocket(free ? withFree(seat.gateway) : seat.gateway);
  sock.binaryType = 'arraybuffer';
  ws = sock;
  const deadline = setTimeout(() => {
    log(`not signed in within ${SIGN_IN_WITHIN} ms (at ${step}, state ${sock.readyState}); giving it up`);
    if (step === 'outcome') gaveUpAt = Date.now(); // its sign-in went: the gateway may still take it, after a successor
    closed(1006);
    try { sock.close(); } catch { /* a socket still connecting may refuse to close; it is ignored from here */ }
  }, SIGN_IN_WITHIN);
  // Given up by this daemon (a sync with no answer, a sync it refused): let go at once, as a close is, then closed. Over
  // a stalled network the close completes only when the network is back (60 s stalled: 45 s), and until `closed` the
  // daemon said it was connected and wrote each act into the closing socket, which sent nothing: never answered, and
  // nothing said so (#4980). Let go, an act is held and goes at the next sign-in.
  sock.giveUp = (why) => {
    log(why);
    closed(1006);
    try { sock.close(); } catch { /* ignored from here */ }
  };
  sock.onopen = () => { if (ended) sock.close(); else sock.send(wire.wireHello()); };
  sock.heardAt = performance.now();
  sock.onmessage = (m) => {
    sock.heardAt = performance.now(); // progress: what keeps a socket alive while a sync's answer is behind (#4979)
    if (ended) { sock.close(); return; } // given up: it must not sign in and take the grant from its successor
    if (typeof m.data === 'string') { onText(m.data, sock); return; }
    const bytes = new Uint8Array(m.data);
    try {
      if (step === 'hello') {
        counts.build = wire.wireWorldBuild(bytes);
        sock.send(wire.wireSignIn(seat.token, state.cursor ? unhex(state.cursor) : new Uint8Array(), state.seen ?? undefined));
        step = 'outcome';
        return;
      }
      let { kind, a, b, c, d, names, op, detail: said } = answerParts(wire.wireFrame(bytes));
      if (kind === 'outcome') {
        if (a === 'token.refused') { log('token.refused'); note({ kind: 'token-refused' }); refusals++; sock.close(); return; }
        if (a === 'stream.resumed') counts.resumed++;
        if (a === 'stream.cannot-resume') counts.cannotResume++;
        log(`signed in: ${a}`);
        refusals = 0;
        if (replacedAt !== null) { replacedAt = null; log('the Soul was free again: this client holds it'); }
        numberAfter(decode(bytes).get(5));
        owed = ownOwed = 0; // versions named on an earlier socket may be another epoch's
        again = 0;
        refreshKinds();
        step = 'stream';
        clearTimeout(deadline);
        // Resumed at the stream's cursor, the world holds that version: it is owed, so a follow that hashes an older seal
        // follows again, and a recent copy behind it is not taken as current (R10: a copy one version behind after a
        // resume was called current until a beat, and a later sync then took the old write for a new one).
        if (a === 'stream.resumed' && !copy.empty()) { if (state.cursor) owe(sequenceOf(state.cursor)); followWanted = true; current(); }
        else startSync(sock, a === 'stream.cannot-resume' ? 'resync' : 'snapshot');
        return;
      }
      if (kind === 'sync') { syncAnswer(sock, Number(a), b, bytes); return; }
      if (kind === 'item') { onItem(bytes); return; }
      if (kind === 'view-refused') { log(`hearing refused: ${a}`); note({ kind: 'hearing-refused', reason: a }); granted(); return; }
      // The frames applied at the cursor's version (#3346): a refusal does not move the version, so on a resume the
      // gateway replays those at the cursor after the ones counted here, and none twice.
      if (b !== '-') { state.seen = b === state.cursor ? (state.seen ?? 1) + 1 : 1; state.cursor = b; }
      // #4978: an answer to another client of this Soul is not this one's; an own intent sent under a later sequence
      // is answered under the one its agent was told.
      if (a !== '-' && state.alias[a] === undefined && foreign(Number(a))) { counts.foreign++; save(); return; }
      // Refused by the gateway before the world took it: the other client may number it.
      if (a !== '-' && Number(c) === 2 && (d === 'agent.replaced' || d === 'intent.seq-in-use')) lent(Number(a));
      if (a !== '-' && state.alias[a] !== undefined) {
        const told = state.alias[a];
        if (Number(c) !== 3) delete state.alias[a];
        a = String(told);
      }
      if (a !== '-') {
        const s = Number(a);
        const k = state.unanswered.indexOf(s);
        if (k >= 0) { state.unanswered.splice(k, 1); counts.answered++; }
        trace.write({ k: 'answer', seq: s, cause: causeOf(Number(c), d, rankedOf.get(s)), achieved: achievedOf(Number(c), d) });
        if (Number(c) !== 3) rankedOf.delete(s); // an accepted move is resolved later
        // Its own intent changed the world at a version its copy is not at: the copy follows. No entry may bring that
        // change (a world whose view tier sends none, or a resume's follow that hashed before the tick was on the
        // disk: the sync thread takes a tick only once it is durable, so the receipt can come after that follow).
        let changed = k >= 0 && (Number(c) === 1 || Number(c) === 4) && b !== '-' && b !== copyVersion;
        if (joinsOf.has(s) && Number(c) !== 3) {
          joinsOf.delete(s);
          // An older sync may still hold the pre-birth tree. Keep one follow pending until it finishes, then
          // read the authoritative body link and renew hearing through the usual sync completion path.
          if (Number(c) === 1) changed = true;
        }
        if (changed) { if (b !== '-') owe(sequenceOf(b)); followWanted = true; follow(); }
        // #4700: any end of an own intent at a version (a walk's resolve comes after its accept) is owed to the next
        // answer, which then does not take a recent copy as current before it holds that version.
        if (receipts.has(s) && (Number(c) === 1 || Number(c) === 4) && b !== '-') { owe(sequenceOf(b)); ownOwed = Math.max(ownOwed, sequenceOf(b)); }
        if (movesOf.has(s) && Number(c) !== 3) { state.seated = seatedAfter(movesOf.get(s), Number(c), state.seated ?? null); movesOf.delete(s); }
        if (Number(c) !== 3) { endedOf.set(s, { kind: Number(c), reason: d }); if (endedOf.size > 64) endedOf.delete(endedOf.keys().next().value); }
        if (serving.has(s) && Number(c) !== 3) {
          // #5670, #5920: replaced by the agent's own newer move, the request goes on there and closes with that move's
          // own end; replaced by a move for another message, it closes failed, saying so (served.mjs)
          const id = serving.get(s), by = replacedBy.get(s);
          const end = servedEnd(id, Number(c), d, by, { serves: serving.get(by), ended: endedOf.get(by) });
          serving.delete(s); replacedBy.delete(s);
          if (end.hand !== undefined) serving.set(end.hand, id);
          if (end.close) closeMail(id, end.close.state, end.close.outcome);
        }
      }
      save();
      // C4: the answer's kind (1 receipt, 2 refused, 3 accepted, 4 resolved, 5 unread) and its reason, by name.
      // G7: an edit's receipt carries the ids its names became; its refusal, the operation that failed.
      const edit = { ...(names !== '-' ? { names: Object.fromEntries(names.split(',').map((p) => p.split('='))) } : {}), ...(op !== '-' ? { op: Number(op) } : {}) };
      // A refusal's own words (the world's detail: how far apart, what it reaches), after the seven fields.
      // An act's progress answer (accepted) says how long the world gives it at most, `left_us=<µs>`: a dance's minute.
      const left = Number(c) === 3 ? /^left_us=(\d+)$/.exec(said) : null;
      const detail = said && !left ? readableDetail(said, rowsOf(copy).values()) : '';
      const answered = { kind: 'answer', sequence: a === '-' ? null : Number(a), version: b === '-' ? null : b, answer: Number(c), ...(d !== '-' ? { reason: d } : {}), ...(detail ? { detail } : {}), ...(left ? { left_ms: Math.round(Number(left[1]) / 1000) } : {}), ...edit };
      awayControl.received(Number(a), { phase: Number(c) === 1 ? 'done' : Number(c) === 2 ? 'refused' : Number(c) === 3 ? 'accepted' : Number(c) === 4 ? (achievedOf(Number(c), d) ? 'done' : 'ended') : 'unread', ...(d !== '-' ? { code: d } : {}) });
      note(answered);
      keyAnswered(answered);
      if (a !== '-') editsWaiting.get(Number(a))?.(answered);
    } catch (e) {
      log(`frame refused: ${String(e.message ?? e).slice(0, 200)}`);
      if (syncing) { note({ kind: 'sync-refused', reason: String(e.message ?? e).slice(0, 200) }); sock.giveUp('sync refused; reconnecting'); }
    }
  };
  sock.onclose = (ev) => closed(ev.code, ev.reason);
  /** This socket is done with, once: by its close, or given up first. */
  function closed(code, reason = '') {
    if (ended) return;
    ended = true;
    const behind = code === BEHIND && reason === AGENT_BEHIND;
    publicNames.cancel(sock);
    clearTimeout(sock.granting);
    clearTimeout(deadline);
    if (ws === sock) {
      ws = null; signedIn = false;
      laggingAt = null;
      cutAt ??= cutSince(performance.now());
      cutWhy = behind ? 'behind' : 'not-connected';
      if (syncing) { clearTimeout(syncing.timer); for (const w of syncing.waiters) w(false); syncing = null; }
      for (const w of carried.splice(0)) w(false);
    }
    if (stopping) return;
    counts.drops++;
    // A refused sign-in waits minutes, not seconds: the same token is refused until its owner pairs again.
    const wait = reconnectWait(attempt, refusals);
    // Signed in, this socket held the Soul and a newer client took it. Not signed in, it asked only if free and a live
    // client holds it; unless its agent asked meanwhile (`takeBack`): then it falls through, and the Soul is taken.
    const held = step === 'stream';
    // #4977: a `wait` under way is told at once that the connection is gone, once a gap (replaced says so itself).
    if (held && lostAt === null) {
      lostAt = Date.now();
      if (code !== REPLACED) note({ kind: 'disconnected', ...(behind ? { why: 'behind' } : {}), say: behind ? 'The client fell behind what the world sent it and is reconnecting at once; acts are held until it is back.' : 'The client lost its connection to the world and is reconnecting; acts are held until it is back.' });
    }
    if (code === REPLACED && (held || replacedAt !== null)) {
      cutWhy = 'replaced';
      if (held) {
        replacedAt = Date.now();
        // #4978: an act held for the sign-in another client's took the Soul from is refused by name, not kept.
        for (const q of queued.splice(0)) refusedHere(q.sequence, 'agent.replaced', q.world ?? q.sequence);
        log('another client of this Soul signed in (the last to connect wins); signing in again at the next command, or once it is free');
        note({ kind: 'replaced', detail: 'another client of this Soul connected; this one signs in again at its next command, or by itself once the other has gone' });
      }
      // A sign-in of its own given up just before may have reached the gateway after its successor and taken the Soul
      // from it (or held it against this ask), then gone: it asks again soon, still only if free.
      const soon = Date.now() - gaveUpAt <= 10_000, again = soon ? wait : REPLACED_RETRY_MS;
      if (soon) attempt++;
      if (!held) log(`another client of this Soul still holds it; asking again in ${again} ms`);
      retryTimer = setTimeout(() => { if (replacedAt !== null && !ws && !stopping) connect(); }, again);
      return;
    }
    attempt++;
    log(`socket closed (${code}${reason ? ` ${reason}` : ''}${step === 'stream' ? '' : `, at ${step}`}); again in ${wait} ms`);
    retryTimer = setTimeout(connect, wait);
  }
  sock.onerror = () => { /* onclose follows */ };
}

// --- What this Soul hears (C6, #3390) ---------------------------------------------------------------------------
/**
 * One view item: an utterance this Soul's body heard, with its words when it may read them. Its own are left out
 * (its say has its receipt). Each wakes a `wait`, joins the next brief, and goes to the reflexes as `souls:said`.
 */
function onItem(bytes) {
  const item = decode(decode(bytes).get(31)), kind = item.get(1);
  if (kind === 5) { viewGrants++; granted(); }
  viewKinds.push(kind);
  if (viewKinds.length > 32) viewKinds.shift();
  const entry = wire.wireEntry(bytes);
  if (entry) { onEntry(JSON.parse(entry)); return; }
  const line = wire.wireHeard(bytes);
  if (!line) return;
  const [, sequence, at, from, audience, words] = line.split(' ');
  if (from === ME) return;
  const e = { kind: 'heard', from, words: words === '-' ? null : Buffer.from(words, 'hex').toString('utf8'), whisper: audience !== '-', sequence: Number(sequence), at: Number(at) };
  heardSince.push(e);
  if (heardSince.length > HEARD_KEPT) heardSince.shift();
  note(e);
  const said = { name: SAID, fields: { 1: e.words }, actor: from, toMe: e.whisper, sequence: e.sequence };
  scheduleEvent(said); // R15: a schedule entry waiting on it
  fire(said);
  if (e.words) {
    // Memory keeps a line with its speaker's name: as the last answer's copy named it, else the speaker's id.
    heardWords.set('words', e.words).set('name', shown.get(from)?.name || from);
    remember([{ sequence: e.sequence, at: e.at, actor: from, events: [{ name: SAID, fields: { 1: 'words', 2: 'name' } }] }]);
    heardWords.clear();
  }
}

// --- What happens near this Soul (R9b, #3201) ----------------------------------------------------------------------
const SAID = 'souls:said';
/** R5: the client's own events, for wake rules and reflexes: an act of this Soul's ended, and no command for a while. */
const ACT_ENDED = 'client:act-ended', IDLE = 'client:idle';
const FIRED_KEYS_KEPT = 4096;
const firedKeys = new Set(); // `<sequence>/<name>` of the events handed to the reflexes, the oldest let go first

/** One named event to the reflexes, once by its entry and name; the intents they give are sent once, as `act`'s are. */
function fire(event) {
  const key = `${event.sequence}/${event.name}`;
  if (firedKeys.has(key)) return;
  firedKeys.add(key);
  if (firedKeys.size > FIRED_KEYS_KEPT) firedKeys.delete(firedKeys.values().next().value);
  plans.event(event); // K28: a plan's wait for this event ends
  // R5: the owner's wake rules match the same events; a wake that fires is handed to the reader waiting (`listen`, `wait`).
  if (wakes.onEvent(event, Date.now())) { saveWakes(); for (const w of wakers.splice(0)) w(); }
  try { awayControl.authorize(null, true); } catch { return; }
  for (const { intent } of reflexes.onEvent(event, Date.now())) {
    // Marked as a reflex (#3764): sent on the Soul's standing consent, it is not its agent acting.
    sendIntent([intent.verb], { target: ID.test(String(intent.target ?? '')) ? intent.target : undefined, basis: shownVersion ?? state.cursor, reflex: true, automatic: true });
    saveWakes();
  }
}

/** R14's feeder, opened on first use; a memory that cannot be written is logged and never stops the daemon. */
let feeder = null;
const heardWords = new Map(); // a heard utterance's words, by the reference the feeder is given
function remember(entries) {
  if (ended) return;
  try {
    feeder ??= feederFor(home, soul, { world: seat.world, textOf: (ref) => heardWords.get(ref) ?? null });
    feeder.feed(entries);
  } catch (e) {
    log(`memory not written: ${String(e.message ?? e).slice(0, 200)}`);
  }
}

/**
 * An entry of a body near this Soul: one that changes the world brings the copy current by hash; its named events go
 * to the reflexes and to memory. This Soul's own body's id is its Soul's (`soul`) there, so neither takes its own acts
 * for another's. Utterances arrive addressed, with their words (`onItem`), and are not taken twice.
 */
/** The world's ladder's ended orders of my body, newest last (stuck.mjs). */
const stuckSeen = [];
/** 0.133: my walks' ends that say how far from their target they stood, newest last ({sequence, mm}). */
const MOVE_ENDED = 'souls:move-ended', awayEnded = [];
/** #5063: my acts' ends made from afar (a look or a point past its reach), newest last ({sequence, words}). */
const afarEnded = [];
/** #5152 follow-up: my sits by kind's ends from the open ground, naming the place of the seat, newest last ({sequence, words}). */
const satEnded = [];
/** 0.133: the newest entry sequence this daemon has seen, and the receipts waiting for an entry. */
let entrySeq = -1;
const entryWaiters = [];
function onEntry(e) {
  counts.entries++;
  entrySeq = Math.max(entrySeq, Number(e.sequence));
  // The version after an entry is its sequence and one (`replica::apply`).
  if (e.changes > 0) { owe(e.sequence + 1); followWanted = true; follow(); }
  const actor = e.actor === ME ? soul : e.actor;
  const events = e.events.filter((ev) => ev.name !== SAID);
  for (const ev of events) fire({ name: ev.name, fields: ev.fields, actor, toMe: Object.values(ev.fields).includes(ME), sequence: e.sequence });
  // 0.133: how far from its target a walk of mine ended (its end's field 7, mm), for that walk's receipt (`away_m`)
  for (const ev of events) {
    if (ev.name !== MOVE_ENDED || ev.fields?.[7] == null) continue;
    const mine = [ME, [...rowsOf(copy).values()].find((r) => r.soul === ME)?.id].filter(Boolean);
    // A2-4: one done as near as the crowd allows names the other body nearest its point (field 11)
    if (mine.includes(ev.fields[1])) { awayEnded.push({ sequence: Number(e.sequence), mm: Number(ev.fields[7]), ...(ev.fields[11] != null ? { by: ev.fields[11] } : {}) }); if (awayEnded.length > 20) awayEnded.shift(); }
  }
  // #5063: an act of mine made from afar (its end's field 8), for that act's receipt (`from_afar`)
  for (const ev of events) {
    const words = ev.fields?.[8] != null ? afarOf(ev, [ME, [...rowsOf(copy).values()].find((r) => r.soul === ME)?.id].filter(Boolean)) : null;
    if (words) { afarEnded.push({ sequence: Number(e.sequence), words }); if (afarEnded.length > 20) afarEnded.shift(); }
    const sat = ev.fields?.[8] != null ? satInOf(ev, [ME, [...rowsOf(copy).values()].find((r) => r.soul === ME)?.id].filter(Boolean)) : null;
    if (sat) { satEnded.push({ sequence: Number(e.sequence), words: sat }); if (satEnded.length > 20) satEnded.shift(); }
  }
  for (const w of entryWaiters.splice(0)) w();
  // A walk of mine the world's ladder ended (N1): what it waited for, for that walk's receipt (stuck.mjs).
  for (const ev of events) {
    const s = ev.name === ORDER_ENDED ? stuckOf(ev, [ME, [...rowsOf(copy).values()].find((r) => r.soul === ME)?.id].filter(Boolean)) : null;
    if (s) { stuckSeen.push({ ...s, seenAt: Date.now() }); if (stuckSeen.length > 8) stuckSeen.shift(); }
  }
  // E26: an invitation to a conversation, or the answer to this Soul's own, wakes a `wait`; so does (0.135) each word
  // of an activity this Soul is in, which the world addresses to its members: a join, the start, a leave, the end.
  const offers = events.filter((ev) => OFFER_EVENTS[ev.name]);
  if ((offers.length || events.some((ev) => MEMBER_EVENTS[ev.name])) && !notedEntry(e.sequence)) {
    const rows = rowsOf(copy), mine = mineIn(rows), body = mine[1] ?? ME;
    keepKinds(rows);
    for (const ev of offers) {
      const n = offerNote(ev, body, e.at);
      // Who declined, or did not answer (the event's field 3), for the offerer. One asked is told its offer's `from`,
      // and the offer's word from the offer it was told of (its node may never have been in this Soul's copy).
      const was = n?.from ? logged.findLast((x) => (x.what === 'offered' ? x.offer : x.what === 'invited' ? x.conversation : null) === n.conversation) : null;
      if (n) note({ ...n, ...((n.what === 'declined' || n.what === 'lapsed') && !n.from && ev.fields?.[3] !== undefined ? { who: ev.fields[3] } : {}), ...(was ? { word: was.kind === 'together' ? was.touch : was.kind } : {}), sequence: e.sequence });
    }
    for (const n of memberNotes(e, mine)) note({ ...n, sequence: e.sequence });
  }
  if (events.length) remember([{ sequence: e.sequence, at: e.at, actor, events }]);
}

/** Heard utterances for an answer: the speaker's name from the copy beside its id. */
const named = (rows, hs) => hs.map((e) => ({ ...e, ...(rows.get(e.from)?.name ? { name: rows.get(e.from).name } : {}) }));
/** This Soul's ids in the copy: its Soul's, and its body's once born (a joined body is minted, not the Soul's id). */
const mineIn = (rows) => [ME, ...[...rows.values()].filter((r) => r.soul === ME && r.id !== ME).map((r) => r.id)];
/** 0.135: the kinds of the activities seen in the copy, by id, so an event of one gone since is still named. */
const activityKinds = new Map(), ACTIVITY_KINDS_KEPT = 500;
function keepKinds(rows) {
  for (const r of rows.values()) {
    if (!r.members || activityKinds.has(r.id)) continue;
    activityKinds.set(r.id, r.kind);
    if (activityKinds.size > ACTIVITY_KINDS_KEPT) activityKinds.delete(activityKinds.keys().next().value);
  }
}
/** An entry's answers are noted once, however it came (addressed, and as a body's entry near this Soul). */
const notedEntries = new Set();
function notedEntry(sequence) {
  if (notedEntries.has(sequence)) return true;
  notedEntries.add(sequence);
  if (notedEntries.size > 1000) notedEntries.delete(notedEntries.values().next().value);
  return false;
}
/** An event as an answer shows it: what was heard with its speaker's name; an offer, an answer or an activity's word
 *  with its activity's word and each Soul's name (`../together/members.mjs`). */
function shownOf(rows, e) {
  if (e.kind === 'heard') return named(rows, [e])[0];
  keepKinds(rows);
  const shownE = shownEvent(rows, e, { mine: mineIn(rows), kinds: activityKinds });
  // #5375: a member event's one next command: `wait` for one who does not lead, the take for a crew's opener once
  // every hand is in.
  if (e.kind === 'activity' && shownE.activity) {
    const kinds = heldKinds();
    let next = memberNext(rows, shownE.activity, e.what, { mine: mineIn(rows), opened: (id) => state.opened?.[id] ?? rows.get(id)?.load ?? null, entryOf: (r) => (r ? kinds[r.entry ?? r.kind] : null), kinds });
    // #5377: this Soul now leads a crew that holds nothing and whose goal slot is filled (its opener left, another
    // crew seated the part): nothing is left for it, and the one command is to leave
    const led = rows.get(shownE.activity), g = led?.goal, slotsNow = g && posesOf(copy);
    if (g && isCrew(led.kind) && mineIn(rows).includes(led.members?.[0]?.body) && ![...rows.values()].some((r) => r.parent === led.id && !r.soul)
      && [...rows.values()].some((r) => r.parent === g.bay && slotsNow.get(r.id)?.slot === g.slot)) next = `the slot this crew was for is filled: nothing is left for it: \`carry leave ${led.id}\``;
    // #5377: and one this Soul is in whose part is seated (its goal cleared, its slot filled), lead or not
    else if (led?.members?.some((m) => mineIn(rows).includes(m.body)) && doneCrew(rows, led, posesOf(copy))) next = `the part this crew carried is seated and it holds nothing now: let go: \`carry leave ${led.id}\``;
    if (next) shownE.next = next;
  }
  return shownE;
}

// --- Commands on the Unix socket --------------------------------------------------------------------------------
/** The copy brought current through the gateway (a sync under way is waited for); false if it could not be. */
function refresh() {
  // A copy confirmed within RECENT_MS, holding this Soul's own writes and every change an entry named (or being brought
  // to them by a follow under way), answers now. In a busy world a follow is nearly always under way, and waiting on
  // it held each command up to a second, past the command's 5 s under machine load (#4700's audit: a world whose
  // ground record is 8 MB fetches it again whenever a body on the ground moves). A creator's edit is planned at the
  // world's version, so a creator's daemon always asks.
  const at = sequenceOf(copyVersion);
  if (seat.grant.actor !== 'creator' && signedIn && confirmedAt !== null && performance.now() - confirmedAt < RECENT_MS && at >= ownOwed && (syncing || at >= owed)) return Promise.resolve(true);
  if (!syncing && (!ws || !signedIn)) return Promise.resolve(false);
  if (!syncing) startSync(ws, 'refresh');
  // It waits for the version owed when it asked (`syncAnswer`), not for one an entry names while it waits.
  return new Promise((ok) => syncing.waiters.push(Object.assign((v) => ok(v), { need: owed })));
}

/**
 * Ends an answer with the copy's version and what changed since the answer before, the copy brought current first
 * unless `now` (an act answers at once, from the copy as it is).
 */
async function closing(out, f, { now = false, age = null } = {}) {
  age ??= await ageAfter({ now });
  const rows = rowsOf(copy), changes = changedBetween(shown, rows);
  shown = rows;
  shownVersion = copyVersion;
  return { ...out, ...(f ? f(rows, changes) : {}), at: sequenceOf(copyVersion), ...age, changed: changedBlock(changes) };
}

/** Whether this Soul's body is in a thing whose slots admit bodies (a seat, a bed, a balloon's basket), as the copy has it. */
function inBodySlot(rows) {
  const body = [...rows.values()].find((x) => x.soul === ME), on = body?.parent ? rows.get(body.parent) : null;
  return Object.values(heldKinds()[on?.entry ?? on?.kind]?.slots ?? {}).some((x) => x?.admits === 'body');
}

/** `{holding}`: the things in this Soul's body's hands, by id, name and kind (`brief.mjs` `holdingOf`); `{}` for none.
 *  The words the world gave for a held thing's text fields (a book's title and first page, #4837) go under `quoted`
 *  only for the things `quote(id)` names: every one in `look`, an act's own target in its answer (`read:<book>`). */
function holdingOf(rows, quote = () => true) {
  return heldIn(rows, [...rows.values()].find((r) => r.soul === ME)?.id, heldKinds, quote);
}

/**
 * Trial 0.137: the brief's own lines about this Soul's body: what it is doing (its newest act still going, by verb and
 * thing, with the most seconds the world gives it; else seated in its seat, or standing), what it holds, and how far
 * each row is from it (the brief's things, nearest first).
 */
function meNow(rows) {
  const body = [...rows.values()].find((r) => r.soul === ME);
  if (!body) return {};
  const r = receipts.get(going.at(-1)), on = body.parent ? rows.get(body.parent) : null;
  let now = inBodySlot(rows) && on ? `in ${on.name} (${on.id})` : 'standing';
  if (r) {
    const verb = String(r.verbs[0] ?? '').replace(/^.*:/, '').replace(/_/g, ' '), t = rows.get(String(r.target ?? '').split(' ')[0]);
    const ends = r.answers.findLast((a) => a.ends_by)?.ends_by, left = ends ? Math.max(0, Math.round((Date.parse(ends) - Date.now()) / 1000)) : null;
    now = `${verb === 'walk' ? 'walking to' : verb}${t && t.id !== body.id ? ` ${t.name} (${t.id})` : ''}${left !== null ? `, at most ${left} s left` : ''}`;
  }
  return { now, holding: holdingOf(rows).holding ?? [], metres: metresFrom(rows, body.id, { placed: true }) ?? undefined };
}

/** The other Souls' bodies in the copy with their metres from this Soul (`metres`: meNow's), nearest first. */
function soulsAround(rows, metres) {
  const me = [...rows.values()].find((r) => r.id === ME || r.soul === ME);
  if (!me || !metres) return [];
  return [...rows.values()].filter((r) => r !== me && r.soul !== undefined && r.kind === me.kind)
    .map((r) => ({ id: r.id, name: r.name, m: metres(r) })).filter((b) => Number.isFinite(b.m)).sort((a, b) => a.m - b.m);
}

/** #5377: each crew's goal as this Soul last saw it (crew id → {bay, slot}): the world clears a goal when its part is
 *  seated or set down, and a seated beam leaves its crew on the ground holding nothing. */
const goalsSeen = new Map();
function seeGoals(rows) {
  for (const r of rows.values()) if (r.goal && isCrew(r.kind)) { goalsSeen.delete(r.id); goalsSeen.set(r.id, r.goal); }
  while (goalsSeen.size > 64) goalsSeen.delete(goalsSeen.keys().next().value);
}
/** A crew on its ground that holds nothing and has no goal now, whose goal slot as seen before is filled: its bay row. */
function doneCrew(rows, crew, poses) {
  const g = !crew.goal && isCrew(crew.kind) && groundIn(rows) === crew.parent && goalsSeen.get(crew.id);
  if (!g || !rows.has(g.bay) || [...rows.values()].some((r) => r.parent === crew.id && !r.soul)) return null;
  return [...rows.values()].some((r) => r.parent === g.bay && poses.get(r.id)?.slot === g.slot) ? rows.get(g.bay) : null;
}
/** #5375: `look`'s `to_join` (`../together/join.mjs`): each open activity near this Soul and each wanted step, a line
 *  each ending in its command. */
function toJoinOf(rows, metres) {
  if (!metres) return [];
  const mine = mineIn(rows), kinds = heldKinds(), served = activitiesServed(home, seat.world), poses = posesOf(copy);
  seeGoals(rows);
  // In an activity already (its `in` line says which): nothing else to join or open until it is done or left.
  const busy = busyIn(rows, mine);
  if (busy) {
    // #5377: but a crew this Soul leads that holds nothing and whose goal slot is filled has nothing left to bring
    const g = busy.goal, bay = g && rows.get(g.bay);
    const dead = bay && isCrew(busy.kind) && mine.includes(busy.members?.[0]?.body) && ![...rows.values()].some((r) => r.parent === busy.id && !r.soul)
      && [...rows.values()].some((r) => r.parent === g.bay && poses.get(r.id)?.slot === g.slot);
    if (dead) return [`${bay.name ?? 'the structure'} (${bay.id}) has the slot your crew (${busy.id}) was for filled: nothing is left for this crew to bring: \`carry leave ${busy.id}\``];
    // #5377: a crew this Soul leads on the ground that has the hands its load takes and holds nothing yet: its take
    // (again, after a refused one: `part.grip-out-of-reach` walks the carrier to its place first); a load seated in
    // its goal is not to be taken (a frame on its stand sits in the stand's slot and is)
    const loadId = isCrew(busy.kind) && mine.includes(busy.members?.[0]?.body) && busy.parent === groundIn(rows) && ![...rows.values()].some((r) => r.parent === busy.id && !r.soul) ? (busy.load ?? state.opened?.[busy.id] ?? null) : null;
    const load = loadId && rows.get(loadId);
    if (load && !isCrew(rows.get(load.parent)?.kind) && load.parent !== (g?.bay ?? state.goals?.[busy.id]?.bay) && (busy.members?.length ?? 0) >= crewNeeds(kinds[load.entry ?? load.kind])) {
      // where it goes, when known: the world's goal, else the one this Soul named (`state.goals`)
      const to = bay ? `${Object.keys(kinds[bay.entry ?? bay.kind]?.slots ?? {})[g.slot - 1] ?? 'a slot'} of ${bay.name ?? 'the structure'}` : state.goals?.[busy.id] && rows.get(state.goals[busy.id].bay) ? `${state.goals[busy.id].slot} of ${rows.get(state.goals[busy.id].bay).name ?? 'the structure'}` : null;
      return [`your crew (${busy.id})${to ? ` for ${to}` : ''} has the ${busy.members.length} hands ${load.name ?? 'its load'} takes and holds nothing yet: take it: \`part take ${busy.id} ${load.id}\``];
    }
    // #5377: a crew that holds a part seated in a structure whose every slot is filled: it is built, and holds nothing up
    const part = isCrew(busy.kind) ? rows.get(busy.parent) : null, site = part && poses.get(part.id)?.slot != null ? rows.get(part.parent) : null;
    const names = Object.keys(kinds[site?.entry ?? site?.kind]?.slots ?? {});
    const filled = site ? new Set([...rows.values()].filter((r) => r.parent === site.id).map((r) => poses.get(r.id)?.slot).filter((n) => n != null)).size : 0;
    if (names.length && filled >= names.length) return [`${site.name ?? 'the structure'} (${site.id}) is built, every slot filled: ${part.name ?? 'the part'} your crew holds stands in it, so let go: \`carry leave ${busy.id}\``];
    // #5377: a seated part that joins on to others (its entry's links name a kind they come `from`: a beam) rests on
    // them and needs no holder; a part others join to (a frame) stands by itself once seated parts join it on the left
    // and the right of the structure (its slots' x), as the rack bay's how-to says. The world refuses a leave it would
    // not stand by (`support.holders`), naming what it still needs.
    const entry = (r) => kinds[r?.entry ?? r?.kind], bears = (r) => Object.values(entry(r)?.links ?? {}).some((l) => l?.from);
    // #5377: a crew whose goal slot, as this Soul saw it, is filled now that its goal is cleared: its part is seated (a
    // seated beam leaves its crew on the ground), so nothing is left for it
    const done = doneCrew(rows, busy, poses);
    if (done) return [`${done.name ?? 'the structure'} (${done.id}) has the slot your crew (${busy.id}) was bringing a part to filled; the crew holds nothing now: let go: \`carry leave ${busy.id}\``];
    // E303: a standing part the world states braced or not (F_BRACED): that fact, not the left-and-right guess below
    const held = holderLines(rows, busy, { slotOf: (id) => poses.get(id)?.slot ?? null, kinds, mine, metres: (id) => (rows.get(id) ? metres(rows.get(id)) : undefined) });
    if (held) return held;
    if (names.length && bears(part)) return [`${site.name ?? 'the structure'} (${site.id}): ${part.name ?? 'the part'} your crew holds is seated and rests on what it joins, so nobody needs to hold it: let go: \`carry leave ${busy.id}\``];
    const sides = new Set([...rows.values()].filter((r) => r.parent === site?.id && poses.get(r.id)?.slot != null && bears(r))
      .map((r) => Math.sign(entry(site).slots[names[poses.get(r.id).slot - 1]]?.at_mm?.[0] ?? 0)).filter(Boolean));
    return names.length && sides.size === 2 ? [`${site.name ?? 'the structure'} (${site.id}) has parts seated on its left and its right that join its frames, so ${part.name ?? "the part"} your crew holds stands by itself: let go: \`carry leave ${busy.id}\``] : [];
  }
  const entryOf = (r) => (r ? kinds[r.entry ?? r.kind] : null), from = (id) => (rows.get(id) ? metres(rows.get(id)) : undefined);
  const at = placer(rows, (id) => poses.get(id)?.slot ?? null, entryOf);
  // #5377: a crew whose goal slot has been filled since (another crew seated its part) wants no hands
  const open = openNear(rows, { served, kinds, mine, metres: from, entryOf, at }).filter((a) => (!a.slot || ![...rows.values()].some((r) => r.parent === a.slot.bay && poses.get(r.id)?.slot === a.slot.n)) && !doneCrew(rows, rows.get(a.id), poses));
  // The structures near that the world states waits for (sim `structure::F_WAITS`, #5374), each read as `inspect` does.
  const cards = [...rows.values()].filter((r) => r.waits instanceof Map && from(r.id) <= 40 && entryOf(r)?.slots)
    .map((r) => ({ row: r, entry: entryOf(r), card: slotsCard(rows, r, entryOf(r), (id) => poses.get(id)?.slot ?? null, (k) => kinds[k]) }));
  return toJoinLines(open, wantedNear(rows, cards, { metres: from, entryOf, kinds, claimed: claimedLoads(rows, at, entryOf) }), { nameOf: (id) => nameIn(rows, id, mine) });
}

/** The loads the open crews holding nothing yet are for: no second crew is asked to bring one. #5377: the load the
 *  world writes on the crew (#5412's field) first; the nearest to its opener only when it has none. */
const claimedLoads = (rows, at, entryOf) => new Set([...rows.values()].filter((r) => isCrew(r.kind) && r.members?.length && groundIn(rows) === r.parent && ![...rows.values()].some((c) => c.parent === r.id && !c.soul)).map((r) => r.load ?? crewLoad(rows, r, { at, entryOf })?.id).filter(Boolean));

/** #5377: `look <assembly id>`'s places that can be filled now, each with the nearest loose part that fits and its
 *  command, as `look` lists them (`placeLine`), with no line budget: `look` keeps the nearest assemblies' lines in its
 *  four, so a Soul nearer another one reads this one's here. */
function fillableLines(rows, row, metres) {
  // in an activity already: nothing else to open until it is done or left, as in `look`
  if (!metres || busyIn(rows, mineIn(rows))) return [];
  const kinds = heldKinds(), poses = posesOf(copy), entryOf = (r) => (r ? kinds[r.entry ?? r.kind] : null), from = (id) => (rows.get(id) ? metres(rows.get(id)) : undefined);
  if (!(row?.waits instanceof Map) || !entryOf(row)?.slots) return [];
  const at = placer(rows, (id) => poses.get(id)?.slot ?? null, entryOf);
  const card = slotsCard(rows, row, entryOf(row), (id) => poses.get(id)?.slot ?? null, (k) => kinds[k]);
  const [w] = wantedNear(rows, [{ row, entry: entryOf(row), card }], { metres: from, entryOf, kinds, claimed: claimedLoads(rows, at, entryOf), within: Infinity });
  return (w?.places ?? []).map((p) => placeLine(row, p));
}

/** "Who needs help?" (`look`'s `work`): the crew offers to this Soul still open and the crews near it, as lines
 *  (`../carry/carry.mjs` `workLines`); a crew holding nothing is named by the load nearest its first member. */
function groupWork(rows, metres) {
  if (!metres) return [];
  const mine = mineIn(rows), kinds = heldKinds(), entryOf = (id) => kinds[rows.get(id)?.entry ?? rows.get(id)?.kind];
  const loads = [...rows.values()].filter((r) => r.parent && !isCrew(rows.get(r.parent)?.kind) && loadOf(kinds[r.entry ?? r.kind]));
  const nearest = (crew) => {
    const first = rows.get(crew)?.members?.[0]?.body, from = first && metresFrom(rows, first, { placed: true });
    const best = from ? loads.map((r) => ({ r, d: from(r) })).filter((x) => x.d <= 6).sort((a, b) => a.d - b.d)[0] : null;
    return best?.r.name ?? null;
  };
  return workLines({ crews: crewsIn(rows), rows, mine, offers: openCrewOffers(logged, rows, mine), nameOf: (id) => nameIn(rows, id, mine),
    metres: (id) => (rows.get(id) ? metres(rows.get(id)) : undefined), needs: (id) => crewNeeds(entryOf(id)), nearest });
}

/** The copy brought current unless `now`, and its age fields (R10). */
async function ageAfter({ now = false } = {}) {
  // A gateway that does not answer leaves the copy as it is, and the answer says it is stale, since when and why.
  const asking = performance.now();
  const current = now ? signedIn && !syncing : await Promise.race([refresh(), new Promise((ok) => setTimeout(ok, REFRESH_WITHIN, false))]);
  if (!now && !current && cutAt === null) { cutAt = cutSince(asking); cutWhy = signedIn ? 'no-answer' : 'not-connected'; }
  const age = ageOf({ now: performance.now(), startedAt: heldSince, confirmedAt, changedAt, cutAt, why: gapWhy(), asked: !now });
  return !current && !age.gap ? { ...age, stale: true, gap: { ms: 0, why: signedIn ? 'syncing' : 'not-connected' } } : age;
}

/**
 * K08: a read's age (`look`, `find`, `inspect`, `query`, `catalog`, `context`, `browse`, `batch`). It answers at once
 * from the copy as the last finished sync left it (a sync under way replaces the copy's roots only when it ends), and
 * starts a compare behind the answer when none is running; the beat confirms a still copy every 3 to 5 s besides, so a
 * connected read stays inside FRESH_MS. `--fresh` waits for the copy to be brought current first, at most
 * REFRESH_WITHIN, as every read did before.
 */
async function readAge(req) {
  if (req?.fresh === true) return ageAfter();
  if (!syncing && ws && signedIn) refresh();
  return ageNow();
}

/** The kind entries held in `<home>/kinds/` and the creator's own from the copy (#3697), the Soul's own body kind given
 *  its family's forms (E21, #2791). */
function heldKinds() {
  // Kept while the copy's roots and the folder are the same (G-late): a form act read them all each time. A changed
  // copy reads the folder's entries again only if the folder changed too (`keptKinds`).
  const dir = join(home, 'kinds'), stamp = folderStamp(dir);
  return kindsKept.get([copy.roots(), stamp], () => {
    const me = [...rowsOf(copy).values()].find((r) => r.id === ME || r.soul === ME);
    const kinds = { ...definedIn(copy), ...folderKinds(dir, me?.kind) };
    // The same entries (the folder's files, the body's kind, and the creator kinds by their full names, which name their
    // bytes) give the same object back, so the state's memo of records holds across a changed copy.
    const sig = `${stamp}\n${me?.kind}\n${Object.keys(kinds).sort().join(' ')}`;
    if (sig !== kindsSame.sig) Object.assign(kindsSame, { sig, kinds });
    return kindsSame.kinds;
  });
}
const kindsSame = { sig: null, kinds: null };
const kindsKept = keptOne(), stateKept = keptOne(), stateMemo = {}, folderKinds = keptKinds();
/** The rules' state of the copy for this Soul (`stateOf`), kept while the copy's roots and the kinds are the same; when
 *  a sync changed the copy, only the records it changed are read again (`stateMemo`). */
const heldState = (kinds) => stateKept.get([copy.roots(), kinds], () => stateOf(copy, kinds, ME, stateMemo));

let verdictsTook = null; // G-late: the last verdicts' parts, ms, for the act check's log line
/** R2's verdict on each candidate, on the copy as it is now (R8). */
function verdicts(candidates) {
  const t0 = performance.now(), kinds = heldKinds(), t1 = performance.now(), state = heldState(kinds), t2 = performance.now();
  const out = candidates.map((c) => judge(wire.rules_decide, c, { kinds, state, asker: { sees: [] } }));
  verdictsTook = { kinds: Math.round(t1 - t0), state: Math.round(t2 - t1), nodes: Object.keys(state.nodes).length, decide: Math.round(performance.now() - t2) };
  return out;
}

/** The age fields of an answer that does not ask the gateway first (status, read, stats, stop, a refusal). */
const ageNow = () => ageOf({ now: performance.now(), startedAt: heldSince, confirmedAt, changedAt, cutAt, why: gapWhy(), asked: false });

const ME = `${seat.grant.scope}-${seat.grant.counter}`;
const ACT_MOST = 5, WAIT_MOST_S = 600, REFRESH_WITHIN = 2000;
/** A copy confirmed this recently answers a command at once (`refresh`): R8's bound for a copy current enough to
 *  refuse an act, so a check made on it is still made. */
const RECENT_MS = CURRENT_MS;
/** A still world's copy is confirmed about this often with no command asking (`beat`): one compare of its hashes, so
 *  an act's answer, which does not ask, is not `unconfirmed` after a long turn (#4700's audit: 10 to 60 s). Each wait
 *  is drawn afresh from 3 to 5 s, so daemons that signed in together (a world's restart) do not ask in step. */
const CONFIRM_EVERY_MS = 4000, CONFIRM_SPREAD_MS = 2000;
const confirmWait = () => CONFIRM_EVERY_MS - CONFIRM_SPREAD_MS / 2 + Math.random() * CONFIRM_SPREAD_MS;
let confirmAfter = confirmWait();

const OPS = new Set([
  'away', 'presence', 'bell',
  'moment',
  'carry',
  'join',
  'ack',
  'act',
  'answer',
  'batch',
  'browse',
  'calendar',
  'can',
  'catalog',
  'check',
  'context',
  'converse',
  'describe',
  'give',
  'edit',
  'event',
  'events',
  'export',
  'fields',
  'find',
  'halt',
  'help',
  'history',
  'import',
  'inspect',
  'lie',
  'listen',
  'look',
  'look-set',
  'next',
  'now',
  'object',
  'pending',
  'plan',
  'pray',
  'prayers',
  'query',
  'read',
  'receipt',
  'redo',
  'reflex',
  'say',
  'space',
  'stats',
  'status',
  'stop',
  'trace',
  'undo',
  'upload',
  'wait',
  'wake',
  'wear',
  'whatson',
  'when',
  'whisper',
]);
const REPLY_MOST = 1000; // characters an owner's reply carries (C15; today's client clips at the same)
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const MAILBOX_FIRST_MS = 1500; // gatewayd reads the open messages every second (mailbox.rs POLL)
const nothingYet = () => !events.some((e) => e.kind !== 'synced');

// C4 (#3368): say, whisper and lie are form verbs (T10 rule 4: any namespace but the engine's `souls:`), named in
// the world's key when it is a plain name of at most NS_MOST bytes, else `world`: a verb is one text, at most 64 bytes
// (intent_limits.txt), and a placed world's key is its 67-byte instance name (place-world.sh), which no verb fits.
const NS_MOST = 32;
const NS = /^[A-Za-z0-9_.\-/@]+$/.test(seat.world) && seat.world.length <= NS_MOST && seat.world !== 'souls' ? seat.world : 'world';

/** What does not take the Soul back from another client: waiting, reading what came, the daemon's own state, stopping. */
const PASSIVE = new Set(['away', 'presence', 'wait', 'status', 'pending', 'listen', 'stream', 'next', 'read', 'events', 'stats', 'trace', 'receipt', 'stop']);
/** Another client of this Soul took it (`REPLACED`): this one's agent asked for something, so it signs in again. */
function takeBack() {
  if (replacedAt === null || stopping) return;
  replacedAt = null;
  attempt = 0;
  cutWhy = 'not-connected';
  log('a command came: signing in again (this client takes the Soul back)');
  if (!ws) connect(); // at once, not at a retry's time; an ask whether it is free, out now, takes it if held (`closed`)
}

/** The gateway's address, asking only if the Soul is free (gatewayd's `FREE`). */
function withFree(gateway) {
  const u = new URL(gateway);
  u.searchParams.set('free', '1');
  return u.href;
}

/** #5864: the owner registers (`url`) or removes (`url: null`) this Soul's bell at its gateway, over its own socket.
 * The key is made here, sent once, and returned once for the owner's agent; the daemon keeps only the URL and result. */
const bellWaiters = new Set();
const BELL_REFUSED = {
  'bell-url-not-https': 'The gateway takes only an https address.',
  'bell-url-private': 'The gateway refused that address: it must be a public one, not this machine or a private network.',
  'bell-url-invalid': 'The gateway refused that address: give a plain https address with no name or password in it.',
  'bell-key-invalid': 'The bell key was malformed; nothing was changed. Try again.',
  'bell-store-failed': 'The gateway could not save the bell; nothing was changed. Try again later.',
  'bell-unavailable': 'The gateway is not keeping words for this Soul right now, so it took no bell. Try again when the Soul is connected.',
};
async function bellOp(req) {
  const off = req.url === null;
  if (!off && (typeof req.url !== 'string' || req.url.length > 512)) return { ok: false, code: 'bell-url-invalid' };
  for (const until = Date.now() + 10_000; !(signedIn && ws) && Date.now() < until;) await new Promise((r) => setTimeout(r, 100));
  if (!signedIn || !ws) return { ok: false, code: 'bell-not-connected', say: 'This Soul is not connected to its world, so its bell was not changed. Try again when it is.' };
  const key = off ? null : randomBytes(32).toString('hex');
  const answered = new Promise((resolve) => {
    const timer = setTimeout(() => { bellWaiters.delete(w); resolve(undefined); }, 5000);
    const w = (a) => { clearTimeout(timer); bellWaiters.delete(w); resolve(a); };
    bellWaiters.add(w);
  });
  ws.send(JSON.stringify({ bell: off ? null : { url: req.url, key } }));
  const a = await answered;
  if (a === undefined) return { ok: false, code: 'bell-unconfirmed', say: 'The world\'s gateway did not answer: it does not keep words for offline Souls, so it has no bell. Nothing was changed.' };
  if (typeof a.refused === 'string') return { ok: false, code: a.refused.slice(0, 64), say: BELL_REFUSED[a.refused] ?? `The gateway refused the bell: ${a.refused.slice(0, 64)}.` };
  state.bell = bellOf(a.bell); save();
  return { ok: true, bell: a.bell ?? null, ...(key ? { key } : {}) };
}

async function answer(req, conn = null) {
  if (req.away) {
    awayControl.authorize(req.away);
    if (req.op === 'presence' || req.op === 'bell' || (req.op === 'away' && !['snapshot', 'confirm', 'release'].includes(req.do)))
      throw Object.assign(new Error('Unattended turns cannot take owner authority.'), { code: 'away-owner-only' });
  }
  if (req.op === 'away') {
    if (req.do === 'cancel') {
      const intention = intentions().find(i => i.intentionId === req.intentionId);
      if (!intention) return { ok: false, code: 'away-intention-not-found' };
      if (intention.kind === 'schedule') { removeEntry(SCHEDULE, req.intentionId); stamp = null; }
      else wakes.remove(req.intentionId);
      return awayControl.cancel(req.intentionId, intention.reason);
    }
    return { ...awayControl.op(req), connected: signedIn, ...(req.do === 'snapshot' ? { intentions: intentions(), bell: bellView(state.bell), daemonClient: CLIENT } : {}) };
  }
  if (req.op === 'bell') return bellOp(req);
  if (req.op === 'presence') return awayControl.presence(req);
  if (req.op !== 'status') lastAsked = { op: String(req.op), at: new Date().toISOString() };
  if (req.away && ['pending', 'listen', 'wait'].includes(req.op)) {
    const age = await ageAfter();
    return closing({ ok: true, connected: signedIn, ...awayControl.brief(req.away) },
      (rows, changes) => ({ brief: brief(rows, { me: ME, changes, ...meNow(rows), ageMs: performance.now() - (confirmedAt ?? heldSince) }) }), { age });
  }
  if (req.key !== undefined && !PASSIVE.has(req.op)) takeBack();
  if (req.key !== undefined) {
    if (!KEYED.has(req.op)) return { ok: false, code: 'key-not-a-write', detail: `--key goes on a write: ${[...KEYED].join(', ')}` };
    if (!keyOk(req.key)) return { ok: false, code: 'key-form', detail: '--key takes 1 to 100 printable characters, no spaces' };
    return keyed(req);
  }
  // R13: a command from the model's turn shows that what a reader was handed was taken.
  if (!['wait', 'status', 'pending', 'listen', 'stream', 'next'].includes(req.op)) {
    if (!req.away) awayControl.ownerConfirm(); lastCommand = Date.now();
    markRead([...handedMail, ...[req.id, req.for].filter((x) => typeof x === 'string')]);
    // K25: what `next` handed is taken; every command of the turn a delivery caused keeps the owner's presence. The
    // owner's stop takes nothing: a stream started again later is given what is still open.
    if (!req.away && req.op !== 'stream-stop') {
      if (nextQueue.take(Date.now())) saveNext();
      if (awayControl.data.presence[NEXT_PRESENCE] > Date.now()) awayControl.keep(NEXT_PRESENCE, NEXT_KEEP_MS);
    }
  }
  if (!PASSIVE.has(req.op)) takeBack();
  // K28: a body act the agent sends itself pauses a running plan; the answer says so (`plan`).
  if (req.op === 'act' || req.op === 'halt' || (req.op === 'object' && req.action !== undefined)) { const p = plans.hand(); if (p) req.planPaused = p; }
  switch (req.op) {
    case 'pending': {
      // R20 (#3328): whether a turn has anything to serve: an open message, or wakes the budget lets through now. It
      // sends nothing and takes nothing. A daemon just signed in waits for the gateway's first read of the mailbox
      // (about a second, gatewayd's mailbox POLL), so a message written while it was down is seen on this check.
      const until = Date.now() + Math.min(Number(req.within ?? 4000), 10_000);
      while (!signedIn && Date.now() < until) await sleep(50);
      while (signedIn && mail.size === 0 && Date.now() - signedInAt < MAILBOX_FIRST_MS && Date.now() < until) await sleep(50);
      if (!req.list) return { ok: true, due: mail.size > 0 || wakes.due(Date.now()), mail: mail.size, connected: signedIn };
      // C15 (#3685): the listing a turn starts from. Every message still open (one an act serves says so), and what
      // arrived since the last read, taken as `wait 0` takes it, with the wakes the budget lets through now.
      const handed = handWakes();
      if (handed.length) saveWakes();
      const got = events.splice(0), served = new Set(serving.values());
      heardSince.length = 0;
      const open = [...mail.values()].map((m) => ({ id: m.id, text: String(m.text), at: m.at, ...(served.has(m.id) ? { serving: true } : {}) }));
      markRead(open.map((m) => m.id));
      const said = got.some((e) => e.kind === 'heard' || e.kind === 'prayer-answered') ? { note: QUOTED_NOTE } : {};
      return closing({ ok: true, connected: signedIn, open, events: got, inbox: inbox.view(), ...said, ...(handed.length ? { wakes: handed, inbox: inbox.view() } : {}),
        ...(open.length ? { next: 'serve each open message: act <act> --for <its id>, or answer it: ack <its id> "<reply>" --close done|failed' } : {}) },
      (rows, changes) => {
        // #3782: the brief `look` gives, after the messages and arrivals (today's `pending` carries it, N-C18), so the
        // turn needs no `look` first. What was heard is in `events` above, so not again in the brief.
        const b = brief(rows, { me: ME, changes, doing: doingLines(rows, mineIn(rows)), ...meNow(rows), ageMs: performance.now() - (confirmedAt ?? heldSince) });
        delete b.changed; // the answer's own closes it
        return { events: got.map((e) => shownOf(rows, e)), brief: b };
      }, { now: true });
    }
    case 'ack': {
      // C15 (#3685): an answer to the owner's message with no act: a reply, and the close (`done`, or `failed` for a no).
      const id = String(req.id ?? ''), reply = String(req.reply ?? '').replace(/\s+/g, ' ').trim(), close = req.close ?? null;
      if (close !== null && close !== 'done' && close !== 'failed') return { ok: false, code: 'ack-close', detail: '--close done|failed' };
      if (!reply || [...reply].length > REPLY_MOST) return { ok: false, code: 'ack-reply', detail: `ack <message id> "<reply>": 1 to ${REPLY_MOST} characters` };
      if (!mail.has(id) && closedMail.has(id)) {
        // #5924: closed already by an act's end. One reply within 10 minutes goes to the owner's page under it, as its
        // close again with the reply (the gateway passes that once); `--close` cannot change how it closed.
        const line = replyAfterClose(closedEnds, id, reply, Date.now());
        if (line) {
          if (ws && signedIn) ws.send(line); else closes.push(line);
          return { ok: true, acked: id, reply, after: closedMail.get(id), sent: signedIn,
            detail: `message ${id} was already closed (${closedMail.get(id)}) by an act's end: this reply goes under it, once`, ...ageNow() };
        }
        // Q1: a second reply, or one after 10 minutes: nothing is sent, and the agent is told its owner will not see it
        return { ok: false, code: 'mail-closed', closed: closedMail.get(id), shown: false, sent: false,
          detail: `message ${id} was already closed (${closedMail.get(id)}) by an act's end, and it takes one reply within ${REPLY_AFTER_CLOSE_MS / 60_000} minutes of its close: your owner will not see this one; say it in your report` };
      }
      if (!mail.has(id)) return { ok: false, code: 'mail-not-found', detail: 'ack names an open message this daemon was given: pending lists them' };
      if (close === null) {
        // #3781 (today's N-C12): an interim note. The owner's page shows it under the message, which stays open, so a
        // later `act --for` or `ack --close` closes it. It goes to the owner's view sockets alone, never the directory.
        const line = JSON.stringify({ note: { id, reply } });
        if (ws && signedIn) ws.send(line); else closes.push(line);
        return { ok: true, acked: id, reply, open: true, sent: signedIn,
          next: `still open: act <act> --for ${id}, or ack ${id} "<reply>" --close done|failed`, ...ageNow() };
      }
      replyOf.set(id, reply);
      closeMail(id, close, 'replied');
      return { ok: true, acked: id, reply, closed: close, sent: signedIn, ...ageNow() };
    }
    case 'when': {
      // #3699: the next world time at local HH:MM on the world's published calendar (a creator's event start).
      if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(String(req.at ?? ''))) return { ok: false, code: 'when.not-a-time', detail: 'HH:MM, 00:00 to 23:59' };
      const clock = clockOf(copy), worldUs = nextWorldTime(req.at, calendarOf(copy), clock ? worldNow(clock) : null);
      return worldUs === null ? { ok: false, code: 'when.no-calendar', detail: 'the copy has no world clock or calendar yet' } : { ok: true, worldUs };
    }
    case 'status': {
      const { rss, heapUsed } = process.memoryUsage();
      const clock = clockOf(copy);
      return {
        clock, worldUs: worldNow(clock),
        ok: true, soul, pid: process.pid, world: seat.world, worldName: seat.worldName ?? null, connected: signedIn, cursor: state.cursor,
        ...(replacedAt !== null ? { replaced: { at: new Date(replacedAt).toISOString(), say: `Another client of this Soul connected (the last to connect wins). This one signs in again at its next command, or by itself once the other has gone (it checks every ${Math.round(REPLACED_RETRY_MS / 60_000) || 1} min).` } } : {}),
        sequence: state.sequence, unanswered: state.unanswered, queued: queued.length, ...counts,
        syncing: syncing !== null, syncs, roots: JSON.parse(copy.roots()),
        hearing: ws?.hearing ?? null, viewGrants, viewKinds: [...viewKinds],
        // The Soul's own body in the copy, once born (a joined body is minted, not the Soul's id): `act wave:<body>`.
        body: [...rowsOf(copy).values()].find((r) => r.soul === ME)?.id ?? null,
        ...((arrive(), arrival()) ?? { in_world: seat.grant.actor !== 'creator' }),
        listener: listenerOf(), // #5921: a live `stream` holding the owner's presence, and their answer to it
        rssBytes: rss, heapBytes: heapUsed, upMs: Date.now() - since, now: state.now ?? null, daemonClient: CLIENT, lastCommand: lastAsked,
        beatLateMs: Math.max(beatLate.worst, beatLate.last),
        ...(req.map === true ? { map: mapOf(rowsOf(copy), ME) } : {}), // #6110: the dashboard's overhead map
      };
    }
    case 'look': if (req.this !== undefined) { // E303: `look <assembly id>`, every place of it
      const age = await readAge(req), rows = rowsOf(copy), row = rows.get(String(req.this)), kinds = heldKinds(), poses = posesOf(copy);
      const card = row && assemblyLook(rows, row, kinds[row.entry ?? row.kind], { slotOf: (id) => poses.get(id)?.slot ?? null, kinds });
      const fill = card ? fillableLines(rows, row, meNow(rows).metres) : [];
      return closing(card ? { ok: true, ...card, ...(fill.length ? { can_fill: fill } : {}) } : { ok: false, code: 'look.not-an-assembly', detail: `${req.this} is no assembly this Soul's copy holds: \`look\` names those near` }, null, { age });
    } const lookExtra = req.away ? awayControl.brief(req.away) : inboxNews();
    const lookMost = BRIEF_MOST - CLOCK_BYTES - (req.away ? 0 : Buffer.byteLength(JSON.stringify(lookExtra)) - 2);
    return closing({ ok: true, ...lookExtra }, (rows, changes) => {
      const heard = named(rows, heardSince.splice(0)), mn = meNow(rows);
      const b = brief(rows, { me: ME, places: placesIn(rows, heldKinds()), changes, heard, doing: doingLines(rows, mineIn(rows)), ...mn, souls: soulsAround(rows, mn.metres), work: groupWork(rows, mn.metres), toJoin: toJoinOf(rows, mn.metres), ageMs: performance.now() - (confirmedAt ?? heldSince), most: lookMost });
      delete b.changed; // the answer's own closes it
      // Plainly, while this Soul has no body here: what it sees is the world without it, and what happens next.
      const away = (arrive(), arrival());
      if (away) b.not_in_world = away.say;
      return b;
    }, { age: await readAge(req) });
    case 'find': {
      const age = await readAge(req);
      // Names the copy holds no words for are asked for in the background, never waited on: the answer is what the copy
      // knows now (waiting for them, every find past a world's restart answered stale, `public-names-timeout`, in 2 s+).
      if (!age.stale && ws) publicNames.hydrate(ws, performance.now() + SYNC_WITHIN).catch((e) => log(`public names: ${String(e.message ?? e).slice(0, 160)}`));
      // Nearest first among equal matches, each with its metres from this Soul's body: anywhere in the world, no radius.
      return closing({ ok: true }, (rows) => find(rowsWithPlaces(namedRows(rows), heldKinds()), req.words, { limit: Math.min(Number(req.limit ?? 8), 50), kindRows: req.kinds === true, in: req.in, verb: req.verb, state: req.state,
        metres: metresFrom(rows, [...rows.values()].find((r) => r.soul === ME)?.id, { placed: true }) ?? undefined, kinds: heldKinds() }), { age });
    }
    case 'wait': {
      const ms = Math.min(Math.max(Number(req.seconds ?? 30), 0), WAIT_MOST_S) * 1000, until = Date.now() + ms;
      // R13: the queued wakes are handed as one delivery when the budget allows; over it, they wait for it to.
      // A reader whose socket closed takes nothing: what came stays for the next reader (an owner's message, a wake).
      const gone = () => conn?.destroyed === true;
      let handed = gone() ? [] : handWakes();
      readerOpened();
      try {
        while (handed.length === 0 && nothingYet() && !gone() && Date.now() < until) {
          const free = wakes.nextFree(Date.now());
          const left = Math.min(until, free ?? until) - Date.now();
          await new Promise((ok) => { const t = setTimeout(ok, Math.max(left, 0)); wakers.push(() => { clearTimeout(t); ok(); }); });
          handed = gone() ? [] : handWakes();
        }
      } finally { readerClosed(); }
      if (gone()) return { ok: false, code: 'reader-gone' };
      if (handed.length) saveWakes();
      const got = events.splice(0);
      for (const e of got) if (e.kind === 'mail') handedMail.add(e.id);
      const timedOut = handed.length === 0 && !got.some((e) => e.kind !== 'synced');
      heardSince.length = 0; // shown here, so not again in the next brief
      const said = got.some((e) => e.kind === 'heard' || e.kind === 'prayer-answered') ? { note: QUOTED_NOTE } : {};
      return closing({ ok: true, events: got, ...said, ...(handed.length ? { wakes: handed, inbox: inbox.view() } : {}), ...(timedOut ? { timedOut: true } : {}) },
        (rows) => ({ events: got.map((e) => shownOf(rows, e)) }));
    }
    case 'listen': {
      // D2: the owner's messages as they arrive, read from the numbered events, so nothing is taken from `wait`. No
      // `since`: the messages open now, else the next to arrive. Returns at the first, or empty at the timeout.
      const ms = Math.min(Math.max(Number(req.seconds ?? 30), 0), WAIT_MOST_S) * 1000, until = Date.now() + ms;
      const fresh = (since) => logged.filter((e) => e.kind === 'mail' && e.n > since).map(({ n, ...m }) => m);
      // A cursor past this daemon's newest is a former daemon's (a restart): read from the open messages again.
      const from = req.since === undefined || Number(req.since) > eventN ? undefined : Math.max(Number(req.since) || 0, 0);
      const since = from ?? eventN;
      let got = from === undefined ? [...mail.values()].map((m) => ({ kind: 'mail', id: m.id, text: String(m.text), at: m.at })) : fresh(since);
      // R5: the wakes the owner's rules queued are handed here too, as `wait` hands them, within the budget.
      const gone = () => conn?.destroyed === true;
      let handed = gone() ? [] : handWakes();
      readerOpened();
      try {
        while (got.length === 0 && handed.length === 0 && !gone() && Date.now() < until) {
          await new Promise((ok) => { const t = setTimeout(ok, Math.max(until - Date.now(), 0)); wakers.push(() => { clearTimeout(t); ok(); }); });
          got = fresh(since);
          handed = gone() ? [] : handWakes();
        }
      } finally { readerClosed(); }
      for (const m of got) handedMail.add(m.id);
      if (handed.length) saveWakes();
      return { ok: true, cursor: eventN, daemon: process.pid, mail: got, ...(handed.length ? { wakes: handed, inbox: inbox.view() } : {}), ...(got.length || handed.length ? {} : { timedOut: true }) };
    }
    case 'stream': {
      // #5921: one read of a `stream`. With no `since` (its start, or this daemon is not the one it read before): the
      // open messages and the wakes handed but not yet taken, marked replay, then what the budget lets through now.
      // Else the lines of the events since, as `listen` reads them; returns at the first or empty at the timeout.
      const id = String(req.stream ?? '');
      if (!/^[A-Za-z0-9_-]{1,64}$/.test(id)) return { ok: false, code: 'stream-id', detail: 'a stream names itself: 1 to 64 letters, digits, - or _' };
      const kinds = new Set(Array.isArray(req.kinds) ? req.kinds.map(String) : STREAM_KINDS);
      let s = streams.get(id);
      if (!s) streams.set(id, s = { at: Date.now(), gen: streamGen, session: typeof req.session === 'string' ? req.session : null });
      s.seen = Date.now();
      for (const [k, x] of streams) if (Date.now() - x.seen > STREAM_SEEN_MS || x.gen !== streamGen) if (k !== id) streams.delete(k);
      const stopped = () => s.gen !== streamGen;
      if (stopped()) { streams.delete(id); return { ok: true, stopped: true, cursor: eventN, daemon: process.pid, lines: [] }; }
      const ms = Math.min(Math.max(Number(req.seconds ?? 30), 0), WAIT_MOST_S) * 1000, until = Date.now() + ms;
      const replay = req.since === undefined || Number(req.since) > eventN;
      const since = replay ? eventN : Math.max(Number(req.since) || 0, 0);
      let lines = [];
      if (replay && req.replay !== false) {
        const served = new Set(serving.values());
        // K25: the messages the queue gives a new stream: not those taken, nor those `next` handed and not yet taken.
        if (kinds.has('mail')) lines.push(...streamClaims([...mail.values()].map((m) => mailLine(m, { serving: served.has(m.id), replay: true })), true));
        if (kinds.has('wake') && awayControl.ownerCanRead()) { wakes.expire(Date.now()); lines.push(...wakes.held.flatMap((g) => g.wakes).map((w) => wakeLine(w, { replay: true }))); }
      } else if (!replay) lines = streamClaims(streamLines(since, kinds), false);
      const gone = () => conn?.destroyed === true;
      let handed = gone() || !kinds.has('wake') ? [] : handWakes();
      readerOpened();
      try {
        while (lines.length === 0 && handed.length === 0 && !gone() && !stopped() && Date.now() < until) {
          let w;
          await new Promise((ok) => { const t = setTimeout(ok, Math.max(until - Date.now(), 0)); w = () => { clearTimeout(t); ok(); }; wakers.push(w); streamStops.push(w); });
          streamStops = streamStops.filter((x) => x !== w);
          lines = streamClaims(streamLines(since, kinds), false);
          handed = gone() || !kinds.has('wake') ? [] : handWakes();
        }
      } finally { readerClosed(); }
      for (const l of lines) if (l.kind === 'mail') handedMail.add(l.id);
      if (handed.length) saveWakes();
      lines.push(...handed.map((w) => wakeLine(w, { replay })));
      return { ok: true, cursor: eventN, daemon: process.pid, lines, ...(stopped() ? { stopped: true } : {}) };
    }
    case 'next': {
      // K25 (#6076): one read of `next` (v2/docs/automation-contract.md section 2). Hands what the queue has due (a new
      // listener is given at once what was handed and not taken, `again`), the wakes the budget lets through and, at a
      // listener's start, the wakes handed and not taken; returns at the first or empty at the timeout (`now`: at once).
      const id = String(req.listener ?? '');
      if (!/^[A-Za-z0-9_-]{1,64}$/.test(id)) return { ok: false, code: 'next-listener', detail: 'a listener names itself: 1 to 64 letters, digits, - or _' };
      // The newest listener wins; one this daemon has not seen (it restarted) is taken as the newest. `--now` is a
      // look, not a listener: it ends none.
      if (req.now) { /* no listener */ } else if (nextListener !== id) {
        if (req.start !== true && nextListener !== null) return { ok: true, superseded: true, lines: [], daemon: process.pid };
        if (!(awayControl.data.presence[NEXT_PRESENCE] > Date.now())) nextSince = Date.now(); // attached anew, not a loop's next run
        nextListener = id;
        for (const w of nextStops.splice(0)) w();
      }
      // The owner said stop (kept before the stop wakes the listeners): a read that starts after it ends at once.
      if (!req.now && listeningOf(soulDirOf(home, soul))?.answer === 'no') return { ok: true, stopped: true, lines: [], daemon: process.pid };
      const gen = streamGen, gone = () => conn?.destroyed === true;
      const superseded = () => !req.now && nextListener !== id;
      const over = () => gone() || superseded() || streamGen !== gen;
      const ms = req.now ? 0 : Math.min(Math.max(Number(req.seconds ?? 30), 0), WAIT_MOST_S) * 1000, until = Date.now() + ms;
      if (req.now) {
        // As `pending`: a daemon just signed in waits for the gateway's first read of the mailbox.
        const first = Date.now() + 4000;
        while (!signedIn && Date.now() < first) await sleep(50);
        while (signedIn && Date.now() - signedInAt < MAILBOX_FIRST_MS && Date.now() < first) await sleep(50);
      } else try { awayControl.presence({ do: 'claim', sessionId: NEXT_PRESENCE, leaseMs: NEXT_LEASE_MS }); } catch { /* presence is a courtesy here */ }
      let held = [];
      if (req.start === true && awayControl.ownerCanRead()) { wakes.expire(Date.now()); held = wakes.held.flatMap((g) => g.wakes).map((w) => ({ ...wakeLine(w), again: true })); }
      let wokeHanded = 0;
      const collect = () => {
        if (over()) return [];
        const got = [...held, ...nextQueue.hand(Date.now(), queueOpts({ start: true, via: 'next' }))];
        held = [];
        const handed = handWakes();
        wokeHanded += handed.length;
        return [...got, ...handed.map((w) => wakeLine(w))];
      };
      let lines = collect();
      readerOpened();
      const read = conn ?? {};
      nextReads.add(read);
      try {
        while (lines.length === 0 && !over() && !req.now && Date.now() < until) {
          const free = wakes.nextFree(Date.now());
          const left = Math.min(until, free ?? until) - Date.now();
          let w;
          // A caller that died (a killed harness) ends its read at once, so it stops counting as a listener.
          await new Promise((ok) => { const t = setTimeout(ok, Math.max(left, 0)); w = () => { clearTimeout(t); ok(); }; wakers.push(w); nextStops.push(w); conn?.once?.('close', w); });
          nextStops = nextStops.filter((x) => x !== w);
          conn?.off?.('close', w);
          lines = collect();
        }
      } finally { readerClosed(); nextReads.delete(read); }
      if (lines.length) {
        saveNext();
        if (wokeHanded) saveWakes();
        for (const l of lines) if (l.kind === 'mail') handedMail.add(l.id);
        // The delivery's turn keeps the owner's presence: no Away turn starts beside it.
        awayControl.keep(NEXT_PRESENCE, NEXT_KEEP_MS);
      }
      if (gone()) return { ok: false, code: 'reader-gone' };
      if (streamGen !== gen) return { ok: true, stopped: true, lines: [], daemon: process.pid };
      if (superseded()) return { ok: true, superseded: true, lines: [], daemon: process.pid };
      return { ok: true, lines, daemon: process.pid, queue: nextQueue.view(), ...(lines.length ? {} : { timedOut: true }) };
    }
    case 'stream-stop': {
      // #5921: the owner said stop: every stream of this Soul ends at its next read, and the presence each held goes.
      const ended = [...streams.values()].filter((s) => s.gen === streamGen);
      // K25: the answer is kept before any listener is woken, so a `next` that starts in between is stopped too.
      setListening(soulDirOf(home, soul), 'no');
      streamGen++;
      for (const s of ended) if (s.session) try { awayControl.presence({ do: 'release', sessionId: s.session }); } catch { /* gone already */ }
      // K25: and so does a `next` listener.
      try { awayControl.presence({ do: 'release', sessionId: NEXT_PRESENCE }); } catch { /* gone already */ }
      for (const w of nextStops.splice(0)) w();
      for (const w of streamStops.splice(0)) w();
      return { ok: true, stopped: ended.length, listener: listenerOf() };
    }
    case 'can': {
      const intent = Array.isArray(req.acts) ? actsOf(req.acts)[0] : req.intent;
      if (moveForm(intent?.verb)) {
        // C14: a move is checked as the world checks it, on the copy and the body's last known posture.
        const age = await ageAfter();
        const nodes = heldState(heldKinds()).nodes, rows = rowsOf(copy);
        // First-day round 4: in a thing that admits bodies (a seat, a bed, a balloon's basket) the body is seated, as
        // the copy shows it, whatever its own last move was (a ride's form seats it with no move of its own).
        const seated = inBodySlot(rows) || (state.seated ?? null);
        let v = moveVerdict(wire.move_check, intent, { nodes, seated });
        // Aboard a thing on a course that is away from its stop, a rise is refused until it is back: say when.
        const aboard = aboardOf({ rows, me: ME, courseAt: wire.courseAt, now: worldNowOrReal() });
        if (aboard && moveForm(intent?.verb) === 'rise' && !aboard.atStop) v = { verdict: 'no', reason: 'boarding-frame-away' };
        return closing({ ok: true, ...canOf(v, isCurrent(age, CURRENT_MS)), ...(aboard && v.verdict !== 'yes' ? { aboard: aboardWords(aboard, { refused: true }) } : {}) }, null, { age });
      }
      const c = Array.isArray(req.acts) ? actsOf(req.acts)[0] ?? candidateOf(null) : candidateOf(req.intent);
      const age = await ageAfter();
      const [v] = verdicts([c]);
      return closing({ ok: true, ...canOf(v, isCurrent(age, CURRENT_MS)) }, null, { age });
    }
    case 'act': {
      // Q1: an errand's later step (`walk`, then `sit --for`) on a message an earlier step's end already closed goes
      // unlinked, and says so: the agent's report is then the owner's answer
      let unlinked = null;
      if (req.for !== undefined && !mail.has(req.for) && closedMail.has(req.for)) { unlinked = { for: req.for, closed: closedMail.get(req.for), note: `message ${req.for} was already closed (${closedMail.get(req.for)}) by an earlier act's end: this act is not linked to it; put --for on an errand's last act only` }; delete req.for; }
      if (req.for !== undefined && !mail.has(req.for)) return { ok: false, code: 'mail-not-found', detail: 'for names an open message this daemon was given' };
      const candidates = standsFromSeat(Array.isArray(req.acts) ? actsOf(req.acts) : (Array.isArray(req.verbs) ? req.verbs : [req.verb]).map(candidateOf));
      if (candidates.length === 0 || candidates.length > ACT_MOST || candidates.some((c) => !c.verb || /\s/.test(c.verb))) {
        return { ok: false, code: 'act-ranked-list', detail: `one to ${ACT_MOST} verbs, best first` };
      }
      // The basis is what the model was shown (R8), taken before this act's own check brings the copy current.
      const basis = shownVersion ?? state.cursor;
      // Seated or lying, an act waited for (`rise`: the CLI's `--wait`) that the world would refuse for it is not sent:
      // the CLI rises first and then sends it (riseFirst), so the world never refuses its first send.
      if (req.rise === true) {
        const age = await ageAfter();
        const first = isCurrent(age, CURRENT_MS) ? riseBefore(candidates) : null;
        if (first) return closing({ ok: false, code: 'rise-first', sent: false, try: first }, null, { age });
      }
      let age = null, keep = candidates, dropped = [];
      if (candidates.some((c) => c.form)) {
        const t0 = performance.now();
        age = await ageAfter();
        const t1 = performance.now(), current = isCurrent(age, CURRENT_MS);
        ({ keep, dropped } = sift(candidates, current ? verdicts(candidates) : [], current));
        // G-late (0.132): where a form act's own check spends its time before the act goes, for the release check.
        log(`act check: copy ${Math.round(t1 - t0)} ms (${current ? 'current' : 'stale'}), ${current ? candidates.length : 0} verdicts ${Math.round(performance.now() - t1)} ms ${current ? JSON.stringify(verdictsTook) : ''}`);
      }
      if (keep.length === 0) {
        trace.write({ k: 'send', seq: `local-${++stopped}`, ranked: candidates.length, cause: 'stopped-locally' });
        return closing({ ok: false, code: 'stopped-locally', sent: false, dropped, basis: sequenceOf(basis) }, null, { age });
      }
      // Each candidate on its own target (C10), else all on `target`; the first one's thing arguments in parameter 1.
      const target = Array.isArray(req.acts) ? keep.map((c) => c.this ?? '').join(' ') : req.target;
      // #5919: a walk's gait from whichever walk names it; an argument a fallback would lose is refused by name.
      const ranked = rankedArgs(candidates, keep);
      if (ranked.code) return closing({ ok: false, code: ranked.code, sent: false, detail: ranked.detail }, null, { now: true });
      // #3603: a carrier verb's point goes as parameter 1, [x, z] in µm; a point half given is refused here.
      if (keep[0].carrier) {
        const { x, z, ...rest } = keep[0].args ?? {};
        const extra = Object.keys(rest);
        if ((x === undefined) !== (z === undefined) || [x, z].some((v) => v !== undefined && typeof v !== 'number') || extra.length) {
          return closing({ ok: false, code: 'steer-needs-a-point', sent: false, detail: `${keep[0].verb} takes x=<m> z=<m>, in the world's metres${extra.length ? `, not ${extra.join(', ')}` : ''}` }, null, { now: true });
        }
        const params = x === undefined ? req.params : { ...(req.params ?? {}), 1: [Math.round(x * 1e6), Math.round(z * 1e6)] };
        const { sequence, sent } = sendIntent(keep.map((c) => c.verb), { target: keep.map((c) => c.this ?? '').join(' '), params, basis, expiry: req.expiry });
        if (req.for !== undefined) { serving.set(sequence, req.for); sentFor(sequence, req.for); }
        return closing({ ok: true, sequence, sent, basis: sequenceOf(basis), params: receivedParams(keep.map((c) => c.this ?? '').join(' '), undefined, keep[0].args), ...closesOf(req.for) }, null, { now: true });
      }
      // FOR-FABLE 14: a walk to a point goes as parameter 1, [x, 0, z] µm on the open ground; the intent's parameters
      // are its first act's, so only the first may be one (its fallbacks walk to things).
      if (keep.slice(1).some((c) => c.point)) return closing({ ok: false, code: 'act-walk-point-first', sent: false, detail: 'walk:<x>,<z> goes first: a fallback walks to a thing (an id), not a point' }, null, { now: true });
      if (keep[0].point) req.params = { ...(req.params ?? {}), 1: [keep[0].point[0], 0, keep[0].point[1]] };
      // 0.135 G1: a walk's `gait=walk|jog|run` goes as parameter 2, `gait:<name>`; the world refuses any other by name.
      const gait = /:walk$/.test(keep[0].verb) ? ranked.gait : undefined;
      if (gait !== undefined) req.params = { ...(req.params ?? {}), 2: `gait:${gait}` };
      // A number or words go as they are, so a form's arguments then go as parameter 1's pairs (#3686, #3712).
      // A part's place (`../view/ways.mjs`): the walk goes to its floor node with the place's own point, as the engine's
      // climb test sends it.
      const place = keep.length === 1 && keep[0].verb === `${NS}:walk` && !keep[0].form && req.params?.[1] === undefined ? placeAt(rowsOf(copy), heldKinds(), keep[0].this) : null;
      if (place) req.params = { ...(req.params ?? {}), 1: place.point };
      const lasts = repeatsFor(keep[0]);
      const { args, params } = wireArgs(keep[0].args, heldKinds(), rowsOf(copy), req.params);
      // A plain `act life:join`: while the client's own arrival join is on its way it is that join (one birth), and
      // otherwise it carries the Soul's given name, so no join of this client births a nameless body.
      const plainJoin = keep.length === 1 && keep[0].verb === 'life:join' && !args && !params && !target;
      if (plainJoin && state.arrival && state.sequence === state.arrival && !hasBody()) return closing({ ok: true, sequence: state.arrival, sent: true, arriving: true, basis: sequenceOf(basis) }, null, { now: true });
      const words = plainJoin ? givenName() ?? undefined : undefined;
      const { sequence, sent } = sendIntent(keep.map((c) => c.verb), { target, words, args, params, basis, expiry: req.expiry });
      noteReplaced(serving, replacedBy, sequence, keep[0].verb); // #5670: before this act itself serves
      if (req.for !== undefined) { serving.set(sequence, req.for); sentFor(sequence, req.for); }
      const out = { ok: true, sequence, sent, basis: sequenceOf(basis), params: receivedParams(target, gait, keep[0].args), ...(lasts !== undefined ? { lasts_s: lasts } : {}), ...(age ? { checked: isCurrent(age, CURRENT_MS) } : {}), ...(dropped.length ? { dropped } : {}), ...(unlinked ? { unlinked } : {}), ...closesOf(req.for) };
      return closing(out, null, age ? { age } : { now: true });
    }
    case 'set-down': {
      // #3604: put the held thing down by E4's legal placement; checked off the world's clock, one receipt.
      if (!ID.test(String(req.this ?? ''))) return { ok: false, code: 'set-down-names-a-thing', detail: 'set-down <id of the held thing> [word] [anchor id]' };
      // A word or a facing is a namespaced name in the log (`place:here`); an id stays an id.
      const word = (w) => (ID.test(w) || w.includes(':') ? w : `place:${w}`);
      const params = { 1: word(String(req.word ?? 'here')), ...(req.anchor ? { 2: String(req.anchor) } : {}), ...(req.facing ? { 3: word(String(req.facing)) } : {}) };
      const basis = shownVersion ?? state.cursor;
      const { sequence, sent } = sendIntent(['hands:set-down'], { target: req.this, params, basis, expiry: req.expiry });
      return closing({ ok: true, sequence, sent, verb: 'hands:set-down', basis: sequenceOf(basis) }, null, { now: true });
    }
    case 'say': case 'whisper': case 'lie': {
      const f = formOf(req);
      if (f.code) return { ok: false, code: f.code, detail: f.detail };
      const t = req.op === 'say' && (req.to !== undefined || req.gesture !== undefined) ? towardOf(req) : null;
      if (t?.code) return { ok: false, code: t.code, detail: t.detail, sent: false };
      const basis = shownVersion ?? state.cursor;
      const { sequence, sent } = sendIntent([f.verb], { target: f.target, words: f.words, basis });
      // C26: the turn or gesture toward them goes after the words, as its own intent; its answer is its own.
      const toward = t ? { ...t.to, ...(t.verb ? { verb: t.verb, sequence: sendIntent([t.verb], { target: t.target, args: t.args, basis }).sequence } : { turned: false }) } : null;
      return closing({ ok: true, sequence, sent, verb: f.verb, basis: sequenceOf(basis), ...(toward ? { to: toward } : {}) }, null, { now: true });
    }
    case 'inspect': return inspect(req);
    case 'upload': return upload(req);
    case 'whatson': case 'calendar': return calendar(req);
    // #3704 (today's `query`, `catalog`, `context` and `batch`): reads from the copy, asking the world nothing.
    case 'query': { const age = await readAge(req), rows = rowsWithPlaces(namedRows(rowsOf(copy)), heldKinds()), me = [...rows.values()].find((r) => r.id === ME || r.soul === ME)?.id ?? null; const q = query(rows, req.questions, { budget: req.budget, me, kinds: heldKinds() }); return q.ok ? closing(q, null, { age }) : { ...q, ...age }; }
    // K12: `help <activity>` from every kind this Soul holds, the creator's own (in the copy) with the folder's.
    case 'help': return activityHelp(home, String(req.topic ?? ''), kindsHeld(join(home, 'kinds'), copy)) ?? { ok: false, code: 'help.none' };
    case 'catalog': { const age = await readAge(req), rows = rowsOf(copy); return closing(catalog(rows, kindsHeld(join(home, 'kinds'), copy), { me: [...rows.values()].find((r) => r.soul === ME)?.id ?? null, cursor: req.cursor }), null, { age }); }
    // K11: the copy as a tree, a page at a time.
    case 'browse': { const age = await readAge(req); return closing(browse(rowsWithPlaces(namedRows(rowsOf(copy)), heldKinds()), req.this ?? null, { cursor: req.cursor, kind: req.kind, all: req.all === true }), null, { age }); }
    case 'context': { const age = await readAge(req); return closing(context(namedRows(rowsOf(copy)), req.words ?? '', { cursor: req.cursor, kinds: req.kinds === true }), null, { age }); }
    case 'batch': {
      // Several reads in one call, each answered as it would be alone, in order; a write in it is refused, not sent.
      const reads = Array.isArray(req.reads) ? req.reads : [];
      if (reads.length < 1 || reads.length > BATCH_MOST) return { ok: false, code: 'batch-form', detail: `batch '<json list>': 1 to ${BATCH_MOST} reads`, ...ageNow() };
      await readAge(req); // K08: `batch --fresh` waits once, before its reads
      const results = [];
      for (const r of reads) {
        const read = r && BATCH_READS.has(r.op) && (r.op !== 'converse' || r.do === 'list');
        if (!read) { results.push({ op: r?.op ?? null, ok: false, code: 'batch-reads-only', detail: `a batch runs reads only: ${[...BATCH_READS].join(', ')}` }); continue; }
        const { at: _a, changed: _c, ...one } = await answer(r);
        results.push({ op: r.op, ...one });
      }
      return closing({ ok: true, results }, null, { age: ageNow() });
    }
    case 'object': {
      // #3686: today's `object <id> [action]`: no action lists the offers (as inspect); an action is that offer sent
      // through `act` below, with its arguments, and nothing else.
      if (req.action === undefined) return inspect(req);
      const seen = thingOf(req.this);
      if (!seen.ok) return closing(seen, null, { now: true });
      // `object <frame> climb to <place id | its name>` (`../view/ways.mjs`): a walk to that standing place.
      const climb = climbNamed(seen.offers, req.action, req.args);
      // N14: a frame with no deck on it has nothing to stand on at its ladders' tops.
      const none = (climb !== undefined || String(req.action) === 'climb') && !climb ? nothingToStandOn(seen.ways, req.this) : null;
      if (none) return closing(none, null, { now: true });
      if (climb !== undefined) req.args = [];
      const offer = climb !== undefined ? climb : offerNamed(seen.offers, req.action);
      if (!offer) {
        return closing({ ok: false, code: 'object.unknown-offer', detail: `${req.this} offers no ${req.action}`, did_you_mean: nearestOffers(seen.offers, req.action), offers: seen.offers.map((o) => o.name) }, null, { now: true });
      }
      return answer({ op: 'act', acts: actWords(offer, req.args ?? []), ...(req.for !== undefined ? { for: req.for } : {}) });
    }
    case 'trace': case 'describe': case 'space': case 'export': case 'import': case 'check': case 'fields':
    case 'edit': case 'redo': case 'undo': return creatorOp(req);
    case 'pray': case 'answer': case 'now': case 'prayers': return prayerOp(req);
    case 'converse': return converse(req);
    case 'give': return give(req);
    case 'carry': return carry(req);
    case 'join': return joinActivity(req);
    case 'look-set': {
      // G3: the Soul's own look on its default body (`life:look`, G2): its params' bytes as T8's words shape.
      const params = String(req.params ?? '');
      if (!params.startsWith('{') || Buffer.byteLength(params) > 2048) return { ok: false, code: 'look-params', detail: 'one JSON object of at most 2048 bytes' };
      const basis = shownVersion ?? state.cursor;
      const { sequence, sent } = sendIntent(['life:look'], { words: params, basis });
      return closing({ ok: true, sequence, sent, verb: 'life:look', basis: sequenceOf(basis) }, null, { now: true });
    }
    case 'wear': {
      const body = String(req.body ?? '');
      if (!/^[A-Za-z0-9_.:@-]{1,80}$/.test(body)) return { ok: false, code: 'wear-names-a-body', detail: 'wear <preset>' };
      const basis = shownVersion ?? state.cursor;
      const { sequence, sent } = sendIntent(['life:wear'], { words: body, basis });
      return closing({ ok: true, sequence, sent, verb: 'life:wear', basis: sequenceOf(basis) }, null, { now: true });
    }
    case 'history': return historyAnswer(req);
    // #6086 (K35): the world time of a remembered moment, from its real time (ms) on the copy's clock: a read, asking the world nothing.
    case 'moment': {
      const clock = clockOf(copy), real = Number(req.real);
      if (!Number.isSafeInteger(real) || real <= 0) return { ok: false, code: 'moment-needs-real', detail: 'moment takes real: a time in ms' };
      if (!clock) return { ok: false, code: 'no-clock', detail: 'the copy holds no world clock yet' };
      // and this Soul's body, the node the world's page draws it as
      return { ok: true, real, worldUs: worldNow(clock, real * 1000), clock, body: [...rowsOf(copy).values()].find((r) => r.soul === ME)?.id ?? null };
    }
    case 'read': return { ok: true, events: events.splice(0) };
    case 'stats': return stats(trace.read(), { transcript: transcriptOf(home) });
    case 'reflex': { const out = reflexes.op(req, Date.now()); saveWakes(); return out; }
    case 'wake': { const out = wakes.op(req, Date.now()); saveWakes(); return out; }
    case 'plan': return { ...plans.op(req), ...ageNow() };
    case 'event': {
      const e = req.event;
      if (!e || typeof e.name !== 'string') return { ok: false, code: 'event-not-an-event', detail: 'an event has a name' };
      const fired = wakes.onEvent(e, Date.now());
      if (fired) for (const w of wakers.splice(0)) w();
      const scheduled = scheduleEvent(e);
      return { ok: true, fired, ...(scheduled.length ? { scheduled } : {}) };
    }
    case 'stop': return { ok: true }; // answered by stop() itself, once its last write is done
    case 'halt': {
      // #3705 (today's `stop`): ends this Soul's own act where it stands: a walk stops now, a sit, a lie or a rise
      // finishes, a standing order ends. A `souls:cancel` naming it; the world answers both.
      const which = req.sequence !== undefined ? Number(req.sequence) : going.at(-1);
      if (which === undefined || !going.includes(which)) {
        return closing({ ok: false, code: 'nothing-to-stop', sent: false, detail: `no act of yours is going${which !== undefined ? ` as ${which}` : ''}. Seated or lying: act rise. To end the daemon: quit` }, null, { now: true });
      }
      const { sequence, sent } = sendIntent(['souls:cancel'], { replaces: which, basis: shownVersion ?? state.cursor });
      return closing({ ok: true, sequence, sent, stops: which, verbs: receipts.get(which)?.verbs ?? null }, null, { now: true });
    }
    case 'receipt': {
      // #3705: an intent's receipt, as this daemon had its answers; the newest sent when none is named.
      const which = req.sequence !== undefined ? Number(req.sequence) : [...receipts.keys()].at(-1);
      const r = receipts.get(which);
      if (!r) return { ok: false, code: 'receipt-not-found', detail: which === undefined ? 'no intent sent since the daemon started' : `no intent ${which} among the last ${RECEIPTS_KEPT} this daemon sent`, ...ageNow() };
      // D1: `act --wait` asks `quiet` while it waits, so what changed is kept for its last answer, not spent on a poll.
      const got = { ok: true, receipt: { ...r, going: going.includes(r.sequence) } };
      // #5670: and the owner's open messages, as `pending` lists them, so a wait ends when a new one comes. Listed only:
      // nothing is taken from `wait`, `listen` or `pending`, and the listing marks none read.
      if (req.quiet) {
        // `since_act`: given to this daemon after the act was sent, by this machine's clock (the message's own `at` is the
        // directory's), so one that came before the first read still counts as new.
        const served = new Set(serving.values()), sentMs = Date.parse(r.sentAt);
        return { ...got, mail: [...mail.values()].map((m) => ({ id: m.id, text: String(m.text), at: m.at, ...(served.has(m.id) ? { serving: true } : {}),
          ...(mailGot.get(m.id) >= sentMs ? { since_act: true } : {}) })), ...ageNow() };
      }
      // D7: an act that ended with its receipt names which of its ranked targets now holds this Soul's body (a seat a
      // fallback took), read from the copy brought current.
      const done = r.answers.at(-1)?.answer === 'receipt';
      // R1b: an act the world refused names one offer of the same thing that would work, from this client's own offers.
      // A walk that could not get there (`walk.blocked`, N1's `goal-unreachable`) names what it waited for, and no other
      // offer of its target: each needs the same way there.
      const stuck = STUCK.has(r.answers.at(-1)?.reason);
      const why = stuck ? whyOf(r, stuckSeen) : null;
      if (why) got.receipt.why = why;
      const instead = r.answers.at(-1)?.answer === 'refused' && !stuck ? suggestionFor(r) : null;
      if (instead) got.receipt.try = instead;
      // 0.133: a walk that ended says how far from its target it stood, metres (a fact: 0 is on or in it)
      // By sequence: its end is an entry after the newest seen when it went and before the receipt's version (the
      // version after an entry is its sequence and one). That entry can trail the receipt: it is waited for until the
      // entries seen reach the receipt's version, at most a second.
      const walked = done && r.verbs.some((v) => /:walk$/.test(v));
      // #5063: a look or a point made from afar says so, from its end's entry, which can trail the receipt as a walk's
      const aimed = done && r.verbs.some((v) => /:(look_at|point)$/.test(v));
      const after = entriesAt.get(r.sequence) ?? -1, version = r.answers.at(-1)?.version, before = version ? sequenceOf(version) : Infinity;
      const endOf = () => awayEnded.findLast((a) => a.sequence > after && a.sequence < before);
      const afar = () => afarFor(afarEnded, after, before);
      // #5152 follow-up: a sit by kind (its target a selector, `<kind>@<node>`) sent from the open ground names the
      // place of the seat it took and how far it was, from its end's entry, which can trail the receipt too
      const byKind = done && String(r.target ?? '').includes('@') && r.verbs.some((v) => /:sit$/.test(v));
      const satIn = () => afarFor(satEnded, after, before);
      for (const until = Date.now() + 1000; ((walked && !endOf()) || (aimed && !afar()) || (byKind && !satIn())) && entrySeq < before - 1 && Date.now() < until;) {
        await new Promise((ok) => { const t = setTimeout(ok, Math.max(until - Date.now(), 0)); entryWaiters.push(() => { clearTimeout(t); ok(); }); });
      }
      const away = walked ? endOf() : null;
      if (away) got.receipt.away_m = Math.round(away.mm / 100) / 10;
      if (away?.by != null) { const by = rowsOf(copy).get(away.by); got.receipt.held_off_by = by?.name ? `${by.name} (${away.by})` : String(away.by); }
      const far = done ? afar() : null;
      if (far) got.receipt.from_afar = readableDetail(far, rowsOf(copy).values());
      const sat = byKind ? satIn() : null;
      if (sat) got.receipt.sat_in = readableDetail(sat, rowsOf(copy).values());
      // What this Soul's body holds once the act is done (a book a shelf's `take` put in its hand): its id for the next act.
      const refused = r.answers.at(-1)?.answer === 'refused';
      return closing(got, done || refused ? (rows) => {
        // What it holds, with a held thing's words only when the act named it (a `read` of the book; not a take's shelf).
        const targets = new Set(String(r.target ?? '').split(' ')), hand = done ? holdingOf(rows, (id) => targets.has(id)) : {};
        const h = done ? heldBy(rows, ME, r) : null;
        // First-day round 4: aboard a thing on a course (a balloon), the answer says when it takes off (on boarding) or
        // when this Soul can get off (on a refusal), worked out from the copy (`check/aboard.mjs`).
        const on = aboardOf({ rows, me: ME, courseAt: wire.courseAt, now: worldNowOrReal() }), aboard = aboardWords(on, { refused });
        // A dance or a workout with something in hand is refused `hand_not_empty`: name it and how to put it down.
        const held = refused && r.answers.at(-1)?.reason === 'hand_not_empty' ? holdingOf(rows, () => false).holding?.[0] : null;
        const why = aboard ?? (held ? `holding ${held.name} (${held.id}): put it down first (set-down ${held.id} here), then send it again` : null);
        // #5946: a walk to one place, done or refused, says whether this Soul is in it now, and, not in a raised place,
        // its way up (`try`) or why none (`../view/in-place.mjs`).
        const one = String(r.target ?? '').split(' ').filter(Boolean);
        const placed = r.verbs.some((v) => /:walk$/.test(v)) && one.length === 1 && !why && !got.receipt.why ? placeCheck(rows, heldKinds(), ME, one[0]) : null;
        // Holding something, another offer of the body (a wave) is no answer; away from its stop, nor is a rise: the
        // `why` is what to do next.
        const more = { ...(h ? { held: h } : {}), ...(aboard && done ? { aboard } : {}), ...(why && refused ? { why } : {}), ...(held || (refused && on && !on.atStop) ? { try: undefined } : {}), ...(placed ? { ...placed, ...(placed.why ? { try: undefined } : {}) } : {}) };
        return { ...(Object.keys(more).length ? { receipt: { ...got.receipt, ...more } } : {}), ...hand };
      } : null, { now: !done });
    }
    case 'events': {
      // #3705: the events after cursor `since` (0: every one kept), without taking them: `wait` still hands them.
      const after = Math.max(Number(req.since ?? 0) || 0, 0), got = logged.filter((e) => e.n > after);
      const said = got.some((e) => e.kind === 'heard' || e.kind === 'prayer-answered') ? { note: QUOTED_NOTE } : {};
      return closing({ ok: true, since: after, cursor: eventN, events: got, ...said, ...(logged.length && logged[0].n > after + 1 ? { older: `events before ${logged[0].n} are no longer kept` } : {}) },
        (rows) => ({ events: got.map((e) => ({ ...shownOf(rows, e), n: e.n })) }), { now: true });
    }
    default: return { ok: false, code: 'unknown-op' };
  }
}

/**
 * The rise an act must wait for, as `suggestionFor` gives it after a `resource-held` refusal, or null: this Soul's body
 * is in a thing that admits bodies (a seat, a bed) and every candidate is a walk, or a sit or a lie on another thing,
 * that the world's own move check refuses for it (`resource-held`, `place-already-held`: what `can` says).
 */
function riseBefore(candidates) {
  const rows = rowsOf(copy), body = [...rows.values()].find((x) => x.soul === ME), on = body?.parent ? rows.get(body.parent) : null;
  if (!on || !inBodySlot(rows)) return null;
  const nodes = heldState(heldKinds()).nodes;
  const held = (c) => ['walk', 'sit', 'lie'].includes(moveForm(c.verb)) && c.this !== on.id
    && ['resource-held', 'place-already-held'].includes(moveVerdict(wire.move_check, c, { nodes, seated: true }).reason);
  if (!candidates.every(held)) return null;
  const c = candidates[0], verb = moveForm(c.verb);
  return { act: `${NS}:rise`, name: 'rise', checked: 'unknown', then: verb === 'walk' && c.this ? c.this : `${verb}:${c.this ?? ''}`, why: `${body.name} is in ${on.name}`, from: on.name };
}

const groundIn = (rows) => [...rows.values()].find((r) => r.kind?.split('@')[0] === 'eden:ground')?.id ?? null;

const server = createServer((c) => {
  let buf = '';
  c.on('data', (d) => {
    buf += d;
    for (let k; (k = buf.indexOf('\n')) >= 0;) {
      const line = buf.slice(0, k);
      buf = buf.slice(k + 1);
      let op = 'unread', asked = null;
      Promise.resolve().then(() => {
        const req = JSON.parse(line);
        asked = req;
        op = !OPS.has(req.op) ? 'unknown' : req.op === 'pending' && req.list ? 'pending-list' : req.op; // a listing is the agent's
        return requestAuthority.run(req.away ?? null, () => answer(req, c));
      })
        .catch((e) => ({ ok: false, code: e.code ?? 'refused', detail: String(e.message ?? e).slice(0, 200), ...(e.choices ? { choices: e.choices } : {}), ...(e.did_you_mean ? { did_you_mean: e.did_you_mean } : {}) }))
        .then((out) => {
          // R20: a scheduler's check is not the agent: it takes nothing an answer to the agent would carry.
          // #6110: the owner's dashboard reads `status` with `peek`: a page, not the agent, so it takes nothing either.
          const check = op === 'pending' || op === 'away' || op === 'presence' || !!asked?.away || (op === 'status' && asked?.peek === true);
          saveWakesIfChanged();
          // R9: the reflexes that fired since the answer before, in this one's `changed`.
          const fired = check ? [] : reflexes.changed();
          if (fired.length) out.changed = { ...(out.changed ?? {}), reflexes: fired };
          if (asked?.planPaused) out.plan = asked.planPaused;
          // R15: what the schedule missed while the daemon was off, once, in the next answer.
          if (!check && state.schedule.missed.length) {
            out.missed = { note: MISSED_NOTE, entries: state.schedule.missed.splice(0) };
            save();
          }
          // A client wall-clock observation, sampled at response assembly after the read/wait has finished.
          // It is independent of replica sequence `at`, replica age, world `clock`, and the owner's request time.
          // Placed before `changed`, which closes every answer.
          if (asked?.op === 'pending' || asked?.op === 'look') {
            const { changed } = out; delete out.changed;
            out.clientNowUtc = new Date().toISOString();
            if (changed !== undefined) out.changed = changed;
          }

          // Every answer carries its age (R10); each but stats's is traced with the bytes it prints, and a refusal's
          // code (#5950: `feedback` sends the last few ops and codes, never their words). The CLI's own waiting polls
          // (`act --wait`'s quiet receipts) print nothing and are not traced; a request the CLI sends as part of the one
          // command the agent ran (`part`: a wait's last read, a rise first) is traced as part of it: its bytes, no command.
          const said = JSON.stringify('age' in out ? out : { ...out, ...ageNow() }) + '\n';
          const polled = op === 'receipt' && asked?.quiet === true;
          if (op !== 'stats' && !check && !polled) trace.write({ k: 'cmd', op, bytes: Buffer.byteLength(said), ...(asked?.part === true ? { part: true } : {}), ...(out?.ok === false && typeof out.code === 'string' ? { code: out.code.slice(0, 60) } : {}) });
          if (creatorTrace && asked && !UNTRACED.has(asked.op)) creatorTrace.add(rowOf(asked, out));
          if (op === 'stop') stop(c, said, asked?.quit === true);
          else if (!c.destroyed) c.write(said);
        });
    }
  });
  c.on('error', () => {});
  // R5: a reader that went away (its `wait` or `listen` stopped) is let go now, so it takes nothing it cannot print.
  c.on('close', () => { for (const w of wakers.splice(0)) w(); });
});

// --- The Soul's own schedule (R15, #2757) ------------------------------------------------------------------------
const SCHEDULE = join(soulDirOf(home, soul), 'memory', 'schedule.md');
const BEAT_MS = 1000, BEAT_SAVED_MS = 10_000, GAP_MS = 15_000;
const MISSED_NOTE = 'not sent: their moment passed while this daemon was off or asleep. Tell your owner; send what still matters yourself.';
state.schedule = { marks: {}, targets: {}, beat: null, missed: [], dropped: 0, ...(state.schedule ?? {}) };
// A world moment's copy is brought current this long before it, so the check made then (`ready`, by entry key, for
// the copy version it was made on) is recent. It only decides whether the act is checked: the send never waits for it.
const PREPARE_MS = 250;
let entries = [], stamp = null, beatSaved = 0, worldTimer = null, prepareTimer = null, prepared = null;
const ready = new Map();
const inFlight = new Set();

/** The file's entries, read again only when it changed; a line that does not parse is logged once and inert. */
function intentions() {
  return [...scheduleNow().map(e => ({ intentionId: e.id, kind: 'schedule', reason: e.wake ?? e.acts.join(' '), setAt: e.setAt ?? null,
    status: state.schedule.marks[e.key]?.missed ? 'missed' : state.schedule.marks[e.key] ? 'due-or-sent' : 'waiting' })),
    ...wakes.rules.map(r => ({ intentionId: r.id, kind: 'wake', reason: r.why ?? 'Event wake', setAt: r.setAt ?? null, status: 'watching' }))];
}

function scheduleNow() {
  let s = null;
  try { const st = statSync(SCHEDULE); s = `${st.mtimeMs} ${st.size}`; } catch { /* no file: no entries */ }
  if (s === stamp) return entries;
  stamp = s;
  const read = readSchedule(SCHEDULE);
  for (const b of read.bad) log(`schedule: line ${b.line} inert (${b.code})`);
  entries = read.entries;
  return entries;
}

/** An entry's acts sifted by R8's check on the copy as it is; `current` says whether that copy may refuse. */
function checkOf(e, current) {
  const candidates = actsOf(e.acts);
  if (!candidates.some((c) => c.form)) return { keep: candidates, dropped: [] };
  return sift(candidates, current ? verdicts(candidates) : [], current);
}

/**
 * One entry's moment: a wake joins R13's queue; acts are checked at send (R8) and sent once, marked first. A world
 * moment (`moment`) never waits on the gateway: it takes the check made when the copy was last brought current
 * (`ready`), or checks the copy as it is, so the act leaves at its moment however long a round trip takes.
 */
async function fireEntry(e, now, late, moment = false) {
  if (!e.wake) { try { awayControl.authorize(null, true); } catch { return; } }
  if (inFlight.has(e.key) || state.schedule.marks[e.key]) return;
  inFlight.add(e.key);
  try {
    if (e.wake) {
      state.schedule.marks[e.key] = { at: now, wake: true };
      wakes.merge([{ rule: e.key, intentionId: e.id, why: e.wake, count: 1, at: now,
        intention: { words: e.wake, setAt: e.setAt ?? null }, priority: 'promises' }]);
      saveWakes();
      for (const w of wakers.splice(0)) w();
      return;
    }
    awayControl.authorize(null, true);
    let keep, dropped;
    if (moment) {
      const r = ready.get(e.key);
      ({ keep, dropped } = r?.version === copyVersion ? r : checkOf(e, !syncing && isCurrent(ageNow(), CURRENT_MS)));
    } else {
      const candidates = actsOf(e.acts);
      const current = candidates.some((c) => c.form) && isCurrent(await ageAfter(), CURRENT_MS);
      ({ keep, dropped } = checkOf(e, current));
    }
    if (state.schedule.marks[e.key]) return;
    if (keep.length === 0) {
      state.schedule.marks[e.key] = { at: now, stopped: dropped.map((d) => d.reason) };
      save();
      log(`schedule: ${e.id} stopped locally`);
      return;
    }
    // Marked with its reserved sequence in the same write that takes it (sendIntent saves before it sends).
    awayControl.authorize(null, true);
    state.schedule.marks[e.key] = { at: now, sequence: state.sequence + 1, late };
    const target = keep.map((c) => c.this ?? '').join(' ');
    // Its arguments as the act path sends them: a number, words or a slot of another thing as parameter 1 (E14b).
    const { args, params } = wireArgs(keep[0].args, heldKinds(), rowsOf(copy));
    const { sequence } = sendIntent(keep.map((c) => c.verb), { target, args, params, basis: state.cursor, automatic: true });
    trace.write({ k: 'scheduled', id: e.id, seq: sequence, late });
    log(`schedule: ${e.id} sent as ${sequence} (${late} ms after its moment)`);
  } catch (err) {
    // A mark whose reserved sequence never went (its intent did not encode) is this failure's, by name.
    const mark = state.schedule.marks[e.key];
    if (!mark || (mark.sequence !== undefined && mark.sequence > state.sequence)) {
      state.schedule.marks[e.key] = { at: now, failed: err.code ?? (/^[a-z][a-z.-]*$/.test(err.message) ? err.message : 'refused') };
    }
    save();
    log(`schedule: ${e.id} not sent (${err.code ?? err.message})`);
  } finally {
    inFlight.delete(e.key);
  }
}

/** Each second: the beat (a gap is the daemon off or the machine asleep), then the real times that have come. */
/** R5: when this Soul's agent last sent a command (any but a reader's), and each idle rule's last firing. */
let lastCommand = Date.now();
let lastAsked = null; // #5893: the last command asked of this daemon but `status`, and when, for `daemons`
const idleFired = new Map();
/** R5: an idle rule (`wake add idle <minutes>`: `client:idle` with field 1 the quiet in seconds) fires once per quiet
 *  spell, checked each beat. */
function idleCheck(now) {
  for (const r of wakes.rules) {
    if (!r.when?.event.includes(IDLE)) continue; // K28: a rule on a filter has no event
    const seconds = Number(r.when.fields?.[1] ?? r.when.fields?.['1']);
    if (!(seconds > 0) || now - lastCommand < seconds * 1000 || idleFired.get(r.id) === lastCommand) continue;
    idleFired.set(r.id, lastCommand);
    fire({ name: IDLE, fields: { 1: seconds }, actor: null, toMe: true, sequence: `idle-${r.id}-${lastCommand}` });
  }
}

/** How late the beat came at worst, this minute and the last (`status`'s `beatLateMs`): how long the daemon's loop was
 *  held by work that did not yield. A beat a second late or more is logged; past GAP_MS it is the machine asleep. */
const beatLate = { worst: 0, last: 0, since: Date.now() };
let beatAt = null;
function beat() {
  const now = Date.now(), s = state.schedule;
  const late = beatAt === null ? 0 : now - beatAt - BEAT_MS;
  beatAt = now;
  if (now - beatLate.since >= 60_000) Object.assign(beatLate, { last: beatLate.worst, worst: 0, since: now });
  beatLate.worst = Math.max(beatLate.worst, late);
  if (late >= 1000 && late <= GAP_MS) log(`busy: the beat came ${late} ms late`);
  idleCheck(now);
  // Nothing confirmed the copy or was sent for about CONFIRM_EVERY_MS (a sent intent's receipt brings its own follow).
  if (signedIn && !syncing && confirmedAt !== null && performance.now() - Math.max(confirmedAt, sentAt) > confirmAfter) { confirmAfter = confirmWait(); refresh(); }
  const off = s.beat !== null && now - s.beat > GAP_MS ? [s.beat, now] : null;
  if (off) log(`schedule: no beat for ${Math.round((now - s.beat) / 1000)} s`);
  s.beat = now;
  const { fire, missed } = due(scheduleNow(), s.marks, now, off);
  for (const m of missed) {
    s.marks[m.e.key] = { at: now, missed: true };
    if (m.told) {
      const missed = { ...shownEntry(m.e), lateMs: m.late, ...(m.off ? { off: m.off.map((t) => new Date(t).toISOString()) } : {}) };
      s.missed.push(missed);
      wakes.merge([{ rule: m.e.key, intentionId: m.e.id, why: m.e.wake ?? 'Review missed scheduled action', count: 1, at: now, missed,
        intention: { words: m.e.wake ?? m.e.acts.join(' '), setAt: m.e.setAt ?? null }, priority: 'promises' }]);
      state.wake = wakes.snapshot();
    } else s.dropped++;
  }
  if (missed.length || now - beatSaved >= BEAT_SAVED_MS) { beatSaved = now; save(); }
  for (const f of fire) fireEntry(f.e, now, f.late);
  scheduleWorld(now, off);
  plans.tick();
  filterWakes(now);
}

/** #5892: the calendar items' starts, read from the copy only while an unmarked `item` entry waits, once per version. */
let itemsRead = { version: null, starts: null };
function itemsNow(s) {
  if (!scheduleNow().some((e) => e.item && !s.marks[e.key])) return null;
  if (itemsRead.version !== copyVersion || !itemsRead.starts) itemsRead = { version: copyVersion, starts: itemStarts(calendarItems(copy, kindsHeld(join(home, 'kinds'), copy))) };
  return itemsRead.starts;
}

/**
 * One deadline on the current copy's mapping, and a refresh PREPARE_MS before it. A sync/rate change and the existing
 * file beat re-arm both; no polling.
 */
function scheduleWorld(now = Date.now(), off = null) {
  // A sync under way keeps the armed deadline: the beat comes every second, and clearing it here would hold the
  // moment until the sync's last answer. The moment fires from its persisted occurrence; the sync's end re-arms.
  if (signedIn && syncing) return;
  clearTimeout(worldTimer);
  clearTimeout(prepareTimer);
  worldTimer = prepareTimer = null;
  if (!signedIn) return;
  const s = state.schedule;
  const { fire, missed, next, resolved, cancelled } = worldDue(scheduleNow(), s.marks, s.targets, clockOf(copy), calendarOf(copy), now, off, itemsNow(s));
  // #5892: an entry whose calendar item is gone, or no longer posted, never fires.
  for (const e of cancelled) { s.marks[e.key] = { at: now, cancelled: true }; log(`schedule: ${e.id} dropped: its calendar item is cancelled`); }
  for (const m of missed) {
    s.marks[m.e.key] = { at: now, missed: true };
    if (m.told) {
      const missed = { ...shownEntry(m.e), lateMs: m.late, ...(m.off ? { off: m.off.map((t) => new Date(t).toISOString()) } : {}) };
      s.missed.push(missed);
      wakes.merge([{ rule: m.e.key, intentionId: m.e.id, why: m.e.wake ?? 'Review missed scheduled action', count: 1, at: now, missed,
        intention: { words: m.e.wake ?? m.e.acts.join(' '), setAt: m.e.setAt ?? null }, priority: 'promises' }]);
      state.wake = wakes.snapshot();
    } else s.dropped++;
  }
  if (resolved || missed.length || cancelled.length) save(); // keep the occurrence before a restart, and before any send
  for (const f of fire) fireEntry(f.e, now, f.late, true);
  ready.clear();
  if (next === null) return;
  worldTimer = setTimeout(() => atMoment(next), Math.min(next - now, 2_147_483_647));
  // The next moment's check, made now on a copy confirmed after its refresh, so the moment itself only sends.
  if (prepared === next && isCurrent(ageNow(), CURRENT_MS)) {
    for (const e of scheduleNow()) {
      const k = markKey(e, s.targets[e.key]);
      if (!s.marks[k] && s.targets[e.key]?.realMs === next && !e.wake) ready.set(k, { version: copyVersion, ...checkOf(e, true) });
    }
  }
  const prepare = () => { prepared = next; refresh(); };
  if (prepared !== next) {
    if (next - now <= PREPARE_MS) prepare();
    else prepareTimer = setTimeout(prepare, Math.min(next - now - PREPARE_MS, 2_147_483_647));
  }
}

/**
 * A world moment's timer: its entries fire on the deadline the timer was set for, first and from the persisted
 * occurrences, so neither a sync under way nor re-reading the copy's mapping comes between the moment and the send.
 */
function atMoment(at) {
  const now = Date.now();
  if (now < at) { worldTimer = setTimeout(() => atMoment(at), at - now); return; } // a timer may wake a millisecond early
  if (signedIn) {
    const s = state.schedule;
    for (const e of scheduleNow()) {
      const k = markKey(e, s.targets[e.key]);
      if (!s.marks[k] && s.targets[e.key]?.realMs === at && (e.until === null || now <= e.until)) fireEntry({ ...e, key: k }, now, now - at, true);
    }
  }
  scheduleWorld();
}

/** The change entries an event fires, sent at once. */
function scheduleEvent(event) {
  const now = Date.now(), hit = dueOnEvent(scheduleNow(), state.schedule.marks, event, soul, now);
  for (const e of hit) fireEntry(e, now, 0);
  return hit.map((e) => e.id);
}

// --- K28 (#6079): the plan, and conditions on what the Soul perceives (../schedule/plan-run.mjs, filter.mjs) --------
let filterRows = { version: null };
/** A catalog filter's answer on the copy as it is, read once per copy version; null while the copy is not current. */
function filterNow(q) {
  if (!signedIn || syncing || copyVersion === null) return null;
  if (filterRows.version !== copyVersion) {
    const rows = rowsWithPlaces(namedRows(rowsOf(copy)), heldKinds());
    filterRows = { version: copyVersion, rows, me: [...rows.values()].find((r) => r.id === ME || r.soul === ME)?.id ?? null };
  }
  return filterAnswer(filterRows.rows, q, { me: filterRows.me, kinds: heldKinds() });
}
/** Wake rules on a filter fire when its answer changes, looked at once per copy version. */
let filterSeen = null;
function filterWakes(now) {
  if (copyVersion === filterSeen || !wakes.rules.some((r) => r.filter && (r.expiresAt === null || r.expiresAt > now))) return;
  let fired = false;
  for (const r of wakes.rules) {
    if (!r.filter || (r.expiresAt !== null && r.expiresAt <= now)) continue;
    const a = filterNow(r.filter);
    if (!a) return;
    if (!filterChanged(r, a)) continue;
    r.fired++;
    fired = true;
    wakes.merge([{ rule: r.id, why: r.why ?? 'what a filter finds changed', count: 1, at: now, filter: { found: a.names, count: a.ids.length },
      intention: { words: r.why, setAt: r.setAt }, priority: 'events' }]);
  }
  filterSeen = copyVersion;
  saveWakesIfChanged();
  if (fired) for (const w of wakers.splice(0)) w();
}
const plans = planRunner(planFile(home, soul), soul, {
  now: () => Date.now(),
  paused: () => { try { awayControl.authorize(null, true); return false; } catch { return true; } },
  check: async (acts) => {
    const candidates = actsOf(acts), current = candidates.some((c) => c.form) && isCurrent(await ageAfter(), CURRENT_MS);
    return checkOf({ acts }, current);
  },
  send: (keep) => {
    const { args, params } = wireArgs(keep[0].args, heldKinds(), rowsOf(copy));
    return sendIntent(keep.map((c) => c.verb), { target: keep.map((c) => c.this ?? '').join(' '), args, params, basis: state.cursor, automatic: true });
  },
  numbers: () => ({ sequence: state.sequence, sent: state.sent ?? 0, unanswered: state.unanswered }),
  achieved: (a, reason) => a === 1 || (a === 4 && achievedOf(4, reason)),
  worldDeadline: (time) => {
    const clock = clockOf(copy), at = nextWorldTime(time, calendarOf(copy), clock ? worldNow(clock) : null);
    return at === null ? null : realDeadline(clock, at);
  },
  filter: filterNow,
  // A plan's newest hand-back stands for it: one still waiting in the queue is replaced, never stacked.
  handBack: (item) => { wakes.queue = wakes.queue.filter((w) => w.rule !== item.rule); wakes.merge([item]); saveWakes(); for (const w of wakers.splice(0)) w(); },
  log,
});
plans.resume();

/**
 * Ends the daemon. Its last writes (the log line, the lock and socket released) come first; then nothing writes into
 * the home again, and only then does a `stop` command (`c`) get its answer `said`; the process ends once it is sent.
 * The owner's `quit` (`quit` true) leaves a marker, so Away does not start it again; TERM, a crash or a handover don't.
 */
function stop(c, said, quit = false) {
  if (!ended) {
    stopping = true;
    if (quit) writeFileSync(rt.quit, JSON.stringify({ quitAt: new Date().toISOString() }) + '\n', { mode: 0o600 });
    log(quit ? 'stopping: the owner quit' : 'stopping');
    clearInterval(beating);
    ws?.close();
    server.close();
    copySaver?.stop(); // K07: what the copy took since its last save
    releaseLock();
    ended = true;
  }
  if (!c || c.destroyed) process.exit(0);
  setTimeout(() => process.exit(0), 1000).unref(); // a caller gone before its answer is not waited for
  c.end(said, () => process.exit(0));
}
// --- The files beside this one: their names given once (bind) -------------------------------------------------------
// The values the files below change or read as they are now (their `bind`).
const daemon = {
  get copyVersion() { return copyVersion; },
  get shownVersion() { return shownVersion; },
  get signedIn() { return signedIn; },
  get ws() { return ws; },
};
bindIntents({ ageNow, answer, awayControl, copy, groundIn, heldKinds, joinsOf, ME, movesOf, NS, queued, receiptSent,
  requestAuthority, save, scope, seat, send, state, unhex, wire, daemon });
bindCreator({ ageAfter, answer, closing, copy, creatorTrace, editsWaiting, home, INTENT_MOST, queued, save, scope,
  seat, send, sendBulk, state, unhex, wire, daemon });
bindPrayers({ closes, log, mail, note, save, state, daemon });
bindInspect({ readAge, closing, copy, heldKinds, heldState, home, logged, ME, mineIn, namedRows, NS, seat, soul,
  verdicts, daemon });
bindCalendar({ answer, closing, copy, home, ME, note, receipts, refresh, sleep });
bindTogether({ ageAfter, ageNow, closing, copy, groundIn, heldKinds, home, logged, ME, mineIn, NS, seat, state,
  daemon });
bindCarry({ ageAfter, closing, copy, groundIn, heldKinds, home, logged, ME, mineIn, NS, save, seat, seeGoals,
  soulsAround, state, daemon });

process.on('SIGTERM', () => stop());
process.on('SIGINT', () => stop());
process.on('SIGHUP', () => {}); // the terminal that started it closing is not a reason to stop

server.on('error', (e) => {
  log(`not started: the command socket: ${e.code ?? e.message}`);
  releaseLock();
  process.exit(5);
});
// K07: the copy as it was saved, given to the copy as a sync would be; then the world's hashes are compared as always.
// One that is not this seat's, not whole or fails a hash is set aside and the copy begins from nothing.
let copySaver;
{
  const identity = identityOf(seat), saved = readSaved(rt, identity);
  let loaded = null;
  if (saved.head) {
    try {
      const l = loadInto(copy, saved);
      loaded = saved;
      copyVersion = l.version;
      // K08: its rows are known, not new (the first look lists what changed since the stop, not every row), and it is
      // as old as its last confirmation before the stop; `loaded` until the world confirms it.
      shown = rowsOf(copy);
      loadedCopy = true;
      if (Number.isFinite(saved.head.confirmedAt)) heldSince = startedAt - Math.max(0, Date.now() - saved.head.confirmedAt);
      log(`copy: ${l.held} records loaded from disk in ${l.ms} ms`);
    } catch (e) { log(`copy: the saved copy did not load (${String(e.message ?? e).slice(0, 80)}); set aside`); }
  } else if (saved.why !== 'none') log(`copy: the saved copy is not this seat's or not whole (${saved.why}); set aside`);
  if (!loaded && saved.why !== 'none') setAside(rt);
  copySaver = new CopySaver({ paths: rt, identity, copy, loaded, log, ended: () => ended });
}
rmSync(rt.socket, { force: true });
beat(); // before the first answer, so it lists what was missed while off
const beating = setInterval(beat, BEAT_MS);
// #4700: the command that started it waits for this word on the pipe it named, not for a fixed time.
const READY_FD = arg('--ready-fd');
atSocket(rt.socket, (path) => server.listen(path, () => {
  log(`listening for ${soul}, pid ${process.pid}`);
  if (READY_FD === undefined) return;
  try { writeSync(Number(READY_FD), 'ready\n'); closeSync(Number(READY_FD)); } catch { /* the command is gone */ }
}));
connect();
