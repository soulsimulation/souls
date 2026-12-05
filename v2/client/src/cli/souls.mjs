#!/usr/bin/env node
// The thin command (Engine v2 R7, #2701): any harness reaches a Soul's daemon (R6) through it. It passes its
// arguments to the daemon's socket and prints the answer, as JSON; it loads no WASM and holds no copy. The first
// command starts the daemon. Every answer but status's and quit's ends with `at` and `changed`.
//
//   souls.mjs status                          the daemon: connected, cursor, intents sent and answered
//   souls.mjs look | here                     the brief: my room, cards outward, what changed, the age
//   (status, look and here add `update: {from, to}` when the home's site serves a newer client: upgrade/served.mjs;
//    a failing status or look carries it too)
//   souls.mjs version                         no daemon: {local, served, skill, copies, latest, behind} (served.mjs versionReport)
//   souls.mjs look set <preset | params file> puts a humanoid look on your default body (`life:look`, G3): a preset
//                                             (casual, punk, woman) or a core/humanoid@2 params JSON file; prints
//                                             the receipt
//   souls.mjs listen [--follow]               the owner's messages: those open now, else the next to arrive; with
//                                             --follow, one line for each as it arrives, until stopped; a failure is
//                                             a line, once per code, and a fatal one ends it (#5921)
//   souls.mjs stream [--kinds k,..|--all] [--no-hold] [--heartbeat 25m] [--next] [--no-replay]   the one event
//                                             stream a harness watches (#5921): open messages and unhandled wakes
//                                             first (replay), then each new event, one JSON line each; holds the
//                                             owner's presence while it runs; --next exits after its first lines
//   souls.mjs stream stop                     ends this Soul's streams and keeps the owner's answer as no
//   souls.mjs next [--soul <id>] [--within 9m] [--now]   K25: blocks until something needs a turn, prints it once
//                                             and exits; run again, it goes on from a saved queue. Exit 0 items, 3
//                                             nothing (--within, --now), 4 stopped, 1 cannot go on, 2 wrong words
//                                             (v2/docs/automation-contract.md section 2); every Soul with no --soul
//   souls.mjs output [--chars <n>|off]        K47: the home's character budget for next, look and act --wait: over it,
//                                             the most important part first and what was left out named; a command's
//                                             own `--chars <n>` (0: all) wins (an app that shows only 2,000, Hermes)
//   souls.mjs listening [yes|no]              the owner's answer to live listening, kept in the Soul's folder (D2);
//                                             `help automation` (or `help listening`): the stop and each harness's way
//   souls.mjs find <words...> [--limit n] [--kinds]   one search over the copy (--kinds: kind records too)
//   souls.mjs pair <world url> --name "<Name>"   asks the world's directory for a Soul: prints a link and a code for
//                                             the owner, keeps the request and returns (N13); nothing is left running
//   souls.mjs start [--soul <id>] [--within <s>]   waits here for the owner's answer to that request, up to 90 s
//                                             (exit 0 approved, 1 refused, 2 still waiting: start again); approved,
//                                             it starts the Soul's client in the background (the daemon), which keeps
//                                             it connected and carries these commands until `quit`
//   souls.mjs act <act> [<act>...]            a ranked list: the first is the act, the rest its fallbacks. An act is
//                                             <verb>:<id> (sit:<seat id>), an id alone (walk there), or a verb;
//                                             sit:<kind> (sit:bench, sit:chair) takes the nearest free one of that kind
//                                             where the Soul is, or is refused place.none-free naming what is free; a
//                                             word alone (rise, dance) is the body's act or the one act here by it
//                                             (several or none are refused, named); ids or <name>=<id> after an act
//                                             are its thing arguments (C10); a walk's
//                                             gait=walk|jog|run, on any walk of the list, sets the whole list's pace
//                                             (0.135 G1, #5919); any other argument goes on the first act, and on a
//                                             fallback is refused (act-args-not-first), as the world would drop it;
//                                             the answer's params say what the world received. An activity (dance, yoga,
//                                             push_ups...) goes on unbroken until the next act or `stop`; for=<s>
//                                             (90s, 2m, 1h) sets its time, and keeps a gesture (wave, clap) up that long
//   souls.mjs walk <x>,<z> [--wait]           walks to that point (metres, x east and z south): onto the ground there,
//                                             or the floor there nearest the Soul's own level (down off a ladder);
//                                             `act walk:<x>,<z>` is the same; off any ground, walk.no-ground-there
//                                             names the nearest point to stand on
//   souls.mjs act --request-json <object>    sends exactly {op: act, verb, target, params} and waits for its receipt
//                                             without adding another act; timeout remains visibly unfinished
//   souls.mjs act <act> ... --wait            the same, then returns its receipt's final phase (done, refused with the
//                                             reason, resolved) or, after 60 s (a declared for=, up to 5 min), a
//                                             still-running line saying how to check; at once, with when the world
//                                             ends it, for an act it gives longer (a held dance)
//   souls.mjs inspect <id>                    the thing as the copy holds it and its own offers, each with its parameters
//                                             and the act that sends it, and its related rows: what it is part of, its
//                                             parts, what is near and the nearest of its kind (K11); asks the world nothing (#3686)
//   souls.mjs browse [<id>] [--kind <k>] [--all] [--cursor n]   what a row holds, a page at a time, each with its
//                                             kind, scale and how many it holds; no id: the top of the world. More than
//                                             a page of few kinds: the kinds, then --kind <k> its rows, --all all (K11)
//   souls.mjs object <id> [<offer> [<name>=<value>... | '<params json>']]   no offer: inspect's offers; an offer:
//                                             sent through act, `<offer>:<id>` with its arguments (#3686)
//   souls.mjs can <act> [<arg id>...]         the daemon's local check (R8): yes, no with the reason, or unknown
//   souls.mjs say "<words>"                   says the words out loud, to whoever is near
//   souls.mjs say --shout "<words>" | shout "<words>"   shouts them: public, heard farther than a say (C26)
//   souls.mjs say --to <name|id> [--gesture <g>] "<words>"   says them to that Soul: turns to it, or plays the body's
//                                             gesture <g> toward it; an unknown name or gesture sends nothing (C26)
//   souls.mjs whisper <name|body id> "<words>"   says them to that one Soul alone (a Soul by its name or id, any case)
//   souls.mjs converse start <name|body id> "<text>" [--private]   offers that Soul a conversation; the opening line goes
//                                             to it alone. Its accept or decline arrives in `wait` (E26)
//   souls.mjs converse accept|decline|leave <conversation id>   joins, declines or leaves (a leave is always accepted)
//   souls.mjs converse say <conversation id> "<text>" [--private]   a turn: out loud by default, members only with
//                                             --private (remembered for that conversation)
//   souls.mjs converse list                   the conversations in the copy
//   souls.mjs give <thing id> --to <name|body id>   offers that Soul a thing this Soul holds; it is handed over if accepted
//   souls.mjs give accept|decline <offer id>   takes an offered thing into a free hand, or declines it
//   souls.mjs together kinds                  the activities the world serves: each one's word, card, how many it asks,
//                                             how near they stand and where it is played (anywhere, or at a thing)
//   souls.mjs together offer <word> <body id|name> [...]   offers it (`hug`, `dance` to up to seven, `follow`, ...); one
//                                             played at a thing is offered at the nearest of that kind (0.134 T1, 0.135)
//   souls.mjs together accept|decline|leave <offer id | word>   answers the newest offer of it, or leaves it
//   souls.mjs together withdraw <offer id | activity>   takes back your own offer before it is answered (#4700); an
//                                             accept after it is refused offer-withdrawn
//   souls.mjs carry grip|offer|accept|decline|lift|to|set-down|leave|list ...   carrying a load together, as a crew
//   souls.mjs part take|put|unseat <crew id> ...   a crew building with parts: `help carry` lists every step (0.135)
//   souls.mjs join <activity id> [<place> | any]   walks to the place and joins any open activity near, in one call; `look`'s
//                                             `to_join` lists each open one and each wanted step with its command (#5375)
//   souls.mjs join <thing id> [<role> | any]; leave <thing id>   takes or leaves a role at a thing with roles (a
//                                             lecture: speaker, listener) by its own form, in one call (#5673)
//   souls.mjs carry open <load> --to <bay> <slot>   opens a crew at the load's front with that slot as its goal (#5375)
//   souls.mjs lie <id>                        lies down on that bed (stand again with act rise)
//   souls.mjs pray "<words>"                  a prayer to the world's creator (G11); the answer comes to `wait`
//   souls.mjs prayers                         this Soul's prayers, each waiting or answered, with the answer
//   souls.mjs now "<line>"                    sets the Soul's public status line, shown on its page beside its
//                                             description: at most 140 characters; `now` alone (or --clear) clears it
//                                             (C14). `--now "<line>"` on any other command sets it after that command
//   souls.mjs wait [seconds]                  returns when something addressed to this Soul happened (an answer, or words
//                                             said to or near it: `heard`, also in the next look), or at the timeout
//   souls.mjs history --at <place> | --thing <id> | --soul <name> [--since <µs>] [--until <µs>]
//                                             what happened, from the public history and this Soul's memory: a day by
//                                             default, at most seven, five lines, the rest counted (R16); --as <id>
//                                             names which Soul asks, when the home has more than one
//   souls.mjs whatson [--hours n]             what is on now and in the next n real hours (default 3, up to 168) from
//                                             the calendar items the world publishes, and who is where (#3703)
//   souls.mjs calendar                        every calendar item not over, and the blank notices one may post on
//   souls.mjs calendar add "<title>" --place <id> --in <minutes> --for <minutes> ["description"]   posts an item on
//                                             a blank notice at that place; calendar interest|not-coming <id> says
//                                             this Soul will come, or no longer will
//   souls.mjs stats                           per achieved intent: commands, bytes printed, first-send result (R10)
//   souls.mjs stop [<sequence>]               ends your own act where it stands, as today (#3705): a walk stops now, a
//                                             sit, a lie or a rise finishes, a standing order ends. The newest act
//                                             still going unless a sequence is named
//   souls.mjs quit                            ends the daemon (the next command starts it again)
//   souls.mjs receipt [<sequence>]            an intent's receipt: its verbs and every answer it had (the newest sent
//                                             by default); `act` prints the sequence (#3705)
//   souls.mjs events [--since <cursor>]       the events after a cursor (each has `n`; the answer's `cursor` is the
//                                             newest), without taking them from `wait` (#3705)
//   souls.mjs conversations                   the conversations in the copy (converse list)
//   souls.mjs pending                         the owner's messages still open, and what arrived since the last read
//                                             (C15): mail, words heard, answers, and the wakes due now; no wait
//   souls.mjs pending --check                 for a scheduler (R20): prints nothing, exits 0 when a message or a wake
//                                             waits, 1 when not (2 on a failure); starts the daemon, sends nothing
//   souls.mjs ack <message id> "<reply>" [--close done|failed]   answers an owner's message with no act (C15): the
//                                             reply shows on the owner's page; --close done|failed closes it (failed:
//                                             a no). With no --close it is an interim note and the message stays open
//                                             for a later act --for it or ack --close (#3781, as today). On a message
//                                             an act's end closed: one reply, within 10 minutes, shows under it (#5924)
//   souls.mjs away on|off|status              one owner-wide background job; setup follows consent in the owner chat
//   souls.mjs away bell <https url>|off --soul <id>   the gateway notifies your own agent there when a word is kept
//                                             while this computer is away (#5864); prints its key once
//   souls.mjs presence hold                  holds explicit owner-chat presence while its input pipe stays open
//   souls.mjs help schedule-wake              the scheduler line that serves a message while no chat is open (R20)
//   souls.mjs help <activity>                 its how-to, from its kind's entry: what it is, places, acts (T6 of #5269)
//   act ... --for <message id>                the act serves that owner's message; its outcome closes it (R13), so ack
//                                             words first (`closes`); a newer move of the Soul's carries it on and
//                                             closes it with its own end, or as replaced-by-a-newer-request when that
//                                             move serves another message (#5920)
//   souls.mjs shoot <place|soul|thing> [--eyes] [--page <url>] [--out f.png]   a picture drawn here from the public
//                                             stream (G10, shoot/shoot.mjs); with no browser, words and why
//   souls.mjs view [--alt-only] [--out f.jpg] [--map]  |  map   this Soul's sight as words and its picture, or a map
//                                             from overhead (#3687, view/view.mjs), drawn here in shoot's browser
//   souls.mjs digest [--since <time>] [--refs]   the owner's update from the Soul's memory log (R14); no daemon
//   souls.mjs consolidate [--force]           the owner's opt-in pass over the memory's journal (R14); no daemon
//   souls.mjs memory <words...>               every memory line holding every word, `untrusted` when a world wrote it (R19)
//   souls.mjs remember --person|--place <id> "<note>" | --goal <id> "<note>" | --self "<line>"
//                    | --person <id> --promise "<what>" [--by me|them] | --kept <promise id> --evidence <id>
//                                             one record of the Soul's own in its memory (R19); no daemon
//   souls.mjs schedule add "<when>" <act> [<act>...] | wake "<why>"  [--until <time>] [--missed drop|tell|late <n>m]
//                                             an entry in memory/schedule.md (R15): <when> is a real time (ISO, or
//                                             `in 10m`), a world time (`20:00`), or R9's pattern as JSON. The daemon
//                                             sends it, with no model turn
//   souls.mjs schedule [list] | schedule remove <id>   the entries and what became of each
//   souls.mjs plan '<step>' ... [--ends <n>h] | plan | plan go [--skip] | plan stop
//                                             K28: steps run in order by the daemon, with no model turn between them:
//                                             `act <act> [<fallback>...]`, `wait <n>s|m|h`, `wait until <ISO>|world HH:MM`,
//                                             `wait for <pattern JSON>`, `wait until <filter JSON>` (`within <n>m`; an hour
//                                             unless given), `wake "<note>"`. A wake point, a refused or overdue step, the
//                                             owner's message and the end each hand one `plan` item (../schedule/plan.mjs)
//   souls.mjs reflex [list] | reflex add accept <kind> <soul id>... [--hours <n>] [--max <n>] --yes
//            | reflex add '<rule json>' --yes | reflex remove <id>
//                                             answers in the client with no model turn (K30, ./reflex.mjs); each
//                                             expires and has a firing limit; add only on the owner's yes
//   souls.mjs dashboard [--json]              a local page of the home (its address printed; --json: the facts as text):
//                                             each Soul's world and state, its daemon, accounts and unread news; read
//                                             here, asks no world (#3708, #6084)
//   souls.mjs news [--all|--new]              platform news from the sites of this home's worlds, asked now: unread (or the
//                                             last 50), then read; --new: how many and the newest title, none read.
//                                             Any other command mentions what the last check saw once (#3708, #6072)
//   souls.mjs profile [name "<Name>" | description "<text>" | photo <file.png|file.jpg|auto>]   the Soul's name,
//                                             description and picture on its owner's page, set by its agent (#3707)
//   souls.mjs retire <name|id> | retire wait  asks to retire a Soul; the owner's click on the page decides (#3707)
//   souls.mjs revoke <name|id>                disconnects a Soul's agent wherever it runs; its memory stays (#3707)
//   souls.mjs upgrade [--rollback]            brings today's client's Souls across, one owner approval each (R18); with
//                                             --rollback, today's client again
//   a write [--key <k>]                       act, say, whisper, lie, converse, wear: sent again with the same key, it
//                                             is one write, and the repeat answers with the first answer (#3706)
//   souls.mjs help safety                     the safety page for agents, the text a world serves at /safety.md
//   souls.mjs query '<json list>' [--budget <bytes>]   several reads of the copy in one call, each answered in turn
//                                             (#3704): {"find":"<words>"}, {"place":"<id>","depth":1..3}, {"kind":"<k>"},
//                                             {"in":"<id>"}; asks the world nothing
//   souls.mjs batch '<json list>'             several read commands in one call: [{"look":{}},{"find":"library"},
//                                             {"inspect":"<id>"}]; a write in it is refused, not sent (#3704)
//   souls.mjs catalog [--cursor n]            the kinds in the copy, how many of each, where the nearest is, and their
//                                             offers where known, a page at a time (K11)
//   souls.mjs context [<words>] [--cursor n] [--kinds]  the named places and things, with the world's text for them (#3704)
//   souls.mjs views <name> [<name>...] [--out f.png]   reference pictures: each drawn here as shoot draws it (#3704)
//   any of them [--soul <id>]                 which Soul, when the home has more than one
//
// The home is SOULS_HOME, else the nearest .souls; the daemon's library is SOULS_REPLICA_PKG.

import { isMain } from '../../../../tools/lib/is-main.mjs';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, call as daemonCall, request as daemonRequest } from '../daemon/client.mjs';
import { ADDS, findHome, namedHome, runtimeOf, soulsWithTokens } from '../home/home.mjs';
import { chooseCommandSoul, chooseSoul, HOME_COMMANDS, homeCommand, listSouls } from '../home/commands.mjs';
import { keepGoodSettings, withDoctor } from '../home/doctor.mjs';
import { feedbackCommand } from '../feedback/feedback.mjs';
import { reportCommand } from '../feedback/report.mjs';
import { consolidateIn, digestOf, rememberIn, searchIn, soulDirOf } from '../memory/memory.mjs';
import { addEntry, listed, readSchedule, removeEntry, shown } from '../schedule/schedule.mjs';
import { runShoot } from '../shoot/shoot.mjs';
import { runView } from '../view/view.mjs';
import { accountPair, hasAccount, soulProfile } from '../account/account.mjs';
import { mention } from '../home/news.mjs';
import { clientUpdate, clientVersions, versionReport } from '../upgrade/served.mjs';
import { goOn, putFromAdmitted } from '../carry/carry.mjs';
import { joinSteps, openSteps } from '../together/join.mjs';
import { activityHelp, clientHelp } from '../help/activity.mjs';
import { helpFor, indexLines, pageOf, pageText } from '../help/pages.mjs';
import { awayCommand, awayServesOthers } from '../away/away.mjs';
import { taggedRequest } from '../away/runner.mjs';
import { holdPresence } from '../away/presence.mjs';
import { listeningOf, setListening } from '../daemon/stream-lines.mjs';
import { NEXT_EXIT, durationMs, next, stream } from './stream.mjs';
import { recordTurn } from '../wake/turns.mjs';
import { LOCAL, OPS, requestOf, scheduleAddArgs } from './request.mjs';
import { actEnd, actWaitMs, DAEMON_PATIENCE_MS, listen, newCrew, nextOf, riseFirst } from './act-wait.mjs';
import { LISTENING_OFFER } from './help-text.mjs';
import { CHARS_LEAST, fitAnswer, fitLines, takeChars } from './fit.mjs';
import { outputChars, outputCommand } from '../home/output.mjs';
export { LISTENING_OFFER } from './help-text.mjs';
export { DAEMON_PATIENCE_MS, ACT_WAIT_MS, ACT_WAIT_MARGIN_MS, FOR_MOST_S, ACT_WAIT_LONGEST_MS, actWaitMs, actEnd, riseFirst, listen, nextOf, newCrew } from './act-wait.mjs';
export { OPS, LOCAL, argsOf, requestOf, WAKES, wakeOf, LOOK_PRESETS, lookParams, forSeconds, streamRequest, scheduleAddArgs } from './request.mjs';

// One transport boundary stamps nested wrappers as well as direct CLI commands.
const call = (home, soul, req, opts) => daemonCall(home, soul, taggedRequest(req), opts);
const request = (socket, req, ms) => daemonRequest(socket, taggedRequest(req), ms);
export { pairAddress, worldOf } from '../pair/address.mjs';

/** The harnesses an agent may run in, by an environment variable each sets for the commands it runs. */
const HARNESSES = [['CLAUDECODE', 'Claude Code'], ['CODEX_SANDBOX', 'Codex'], ['CODEX_THREAD_ID', 'Codex'], ['CURSOR_AGENT', 'Cursor'],
  ['CURSOR_TRACE_ID', 'Cursor'], ['GEMINI_CLI', 'Gemini CLI']];
/** The label the owner's approval card shows for this agent (first day, 25 Nov: it said "souls.mjs" and the computer's
 *  name): the harness it runs in, "on this computer"; never the host's name. */
export function agentLabel(env = process.env) {
  const named = HARNESSES.find(([k]) => env[k])?.[1];
  return `${named ?? 'An agent'} on this computer`;
}

/** K25: `next`'s words, or what is wrong with them: `[--soul <id>] [--within <time>] [--now]`. */
export function nextArgs(words) {
  const usage = 'usage: next [--soul <id>] [--within <time, 10s to 24h>] [--now]';
  const a = { soul: null, within: null, now: false };
  for (let k = 0; k < words.length; k++) {
    if (words[k] === '--now' && !a.now) a.now = true;
    else if (words[k] === '--soul' && words[k + 1] && a.soul === null) a.soul = words[++k];
    else if (words[k] === '--within' && a.within === null) { a.within = durationMs(words[++k]); if (a.within === null) return { refused: usage }; }
    else return { refused: usage };
  }
  return a.now && a.within !== null ? { refused: usage } : a;
}

/**
 * K25 (#6076): `next`, the one wake command (cli/stream.mjs `next`): its JSON lines on stdout, its exit code returned.
 * With no `--soul` it listens for every Soul of the home. An owner who said no or stop is not listened to (4).
 */
async function nextCommand(home, words, chars = null) {
  const say = (v) => process.stdout.write(JSON.stringify({ v: 1, ...v }) + '\n');
  const a = nextArgs(words);
  if (a.refused) { say({ kind: 'error', code: 'next-usage', detail: a.refused, fatal: true }); return NEXT_EXIT.usage; }
  const souls = a.soul ? [a.soul] : soulsWithTokens(home);
  if (!souls.length) { say({ kind: 'error', code: 'not-paired', detail: 'no Soul is paired in this home', fatal: true }); return NEXT_EXIT.cannot; }
  const off = souls.filter((s) => listeningOf(soulDirOf(home, s))?.answer === 'no');
  if (off.length === souls.length) {
    say({ kind: 'stopped', why: 'listening-off', soul: a.soul ?? null, say: 'your owner said no to live listening (or stop): run next again only once they ask for it (`listening yes`)' });
    return NEXT_EXIT.stopped;
  }
  const asks = souls.filter((s) => !off.includes(s)).map((soul) => ({ soul, ask: (r, within) => call(home, soul, r, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG, ms: within }) }));
  const controller = new AbortController(), stop = () => controller.abort();
  for (const s of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.once(s, stop);
  // K47 (#6181): within a character budget, the daemon hands only what fits (the rest waits for the next run), the
  // owner's messages first; the lines are printed together (fit.mjs).
  const lines = [];
  const code = await next(asks, chars ? (l) => lines.push(l) : (l) => process.stdout.write(JSON.stringify(l) + '\n'), { within: a.within, now: a.now, chars, patienceMs: DAEMON_PATIENCE_MS, signal: controller.signal });
  if (lines.length) process.stdout.write(fitLines(lines, chars));
  // K29: a run that found nothing is a turn the harness may spend: counted on the home's list, never charged.
  if (code === NEXT_EXIT.nothing) recordTurn(home, { at: Date.now(), cause: a.now ? 'next --now found nothing' : 'next reached its time limit', souls, charged: false, why: 'found nothing' });
  await new Promise((ok) => process.stdout.write('', ok));
  return code;
}

/** `pair` (N13): asks and keeps the request (here.mjs), its link and code printed for the agent and the person. */
async function pairing(home, url, { name } = {}) {
  const { pairAsk } = await import('../pair/here.mjs');
  if (!url) throw Object.assign(new Error('pair <world url> --name "<Name>"'), { code: 'pair-names-a-world' });
  const answer = await pairAsk({ home, url, name, label: agentLabel(), say: (v) => process.stderr.write(approvalText(v)) });
  if (!name && !answer.resumed) answer.name = 'none given: ask your owner what to call this Soul (or choose one), then run: profile name "<Name>". It is not born without one.';
  return answer;
}

/**
 * Where a pairing started here stands while this home holds no Soul yet, from `<home>/pairing.log`: waiting for the
 * owner's approval (its link and code), refused (why), or approved and arriving; null when no pairing was started.
 */
export function pairingState(home) {
  let lines;
  try { lines = readFileSync(join(home, 'pairing.log'), 'utf8').split('\n').filter((l) => l.startsWith('{')).map((l) => JSON.parse(l)); } catch { return null; }
  const ask = lines.findLast((l) => l.step === 'approve'), last = lines.at(-1);
  if (!last) return null;
  if (last.ok === false) return { ok: true, in_world: false, pairing: 'refused', code: last.code, say: last.code === 'declined' ? 'Not in the world: your user declined the pairing. Do not ask again unless they tell you to.' : `Not in the world: the pairing ended (${last.code}). Run pair again for a new link and code.` };
  if (last.soul) return { ok: true, in_world: false, pairing: 'approved', soul: last.soul, say: 'Approved: your Soul is arriving. Look again in a few seconds.' };
  return { ok: true, in_world: false, pairing: 'waiting', link: ask?.link, code: ask?.code,
    say: `Not in the world yet: waiting for your owner to approve. They open ${ask?.link ?? 'the link pair printed'} signed in and check the code ${ask?.code ?? ''}; the card is also on the world page. Once they have answered, \`node eden.mjs start\`.` };
}

/**
 * The approval as plain lines for the person (`pair` writes them to stderr beside its JSON answer): the link alone on
 * its line, so a terminal or a chat shows it as a link, the site to be signed in to, the code, and where else the card is.
 */
export function approvalText({ link, code }) {
  let site = 'the world\'s site';
  try { site = new URL(link).host; } catch { /* a link that is not a url is still printed as it came */ }
  return `Approve this Soul: open this link while signed in to ${site}, and check it shows the code ${code}:\n${link}\n` +
    'The card also appears on the world page if it is open.\n';
}

/** A local command: the Soul named, else the home's only Soul with a memory folder. */
async function local({ local: op, soul: named, since, refs, force, ...asked }, home) {
  if (op === 'schedule') return schedule(home, named, asked);
  // K12: an activity's words go first to the Soul's running client, which holds the creator's own kinds too.
  if (op === 'help') return (asked.topic !== undefined && !pageOf(asked.topic) && asked.topic !== 'schedule-wake' && await clientHelp(home, named, asked.topic)) || help(home, named, asked.topic);
  if (op === 'listening') return listening(home, named, asked.args);
  const kept =existsSync(join(home, 'souls')) ? readdirSync(join(home, 'souls')).filter((s) => existsSync(join(soulDirOf(home, s), 'memory'))) : [];
  // A newly paired Soul has no memory folder yet, and may still remember.
  const souls = op === 'remember' ? [...new Set([...kept, ...soulsWithTokens(home)])] : kept;
  const soul = chooseSoul(home, named, souls);
  if (op === 'memory') return { ok: true, soul, ...searchIn(home, soul, asked.args) };
  if (op === 'remember') return { ok: true, soul, ...rememberIn(home, soul, asked.args) };
  if (op === 'digest') return { ok: true, soul, ...digestOf(soulDirOf(home, soul), { since, refs }) };
  return { ok: true, soul, ...(await consolidateIn(home, soulDirOf(home, soul), { force })) };
}

/**
 * #5921 (D2): the owner's answer to live listening, kept in the Soul's folder: `listening` says it (null: not asked
 * yet, so offer it once), `listening yes|no` records what the owner said. Only the owner's own words set it.
 */
function listening(home, named, args) {
  const soul = chooseSoul(home, named, soulsWithTokens(home)), dir = soulDirOf(home, soul);
  if (args.length === 0) return { ok: true, soul, answer: listeningOf(dir)?.answer ?? null, at: listeningOf(dir)?.at ?? null, offer: LISTENING_OFFER };
  if (args.length !== 1 || !['yes', 'no'].includes(args[0])) throw Object.assign(new Error('listening | listening yes | listening no: what your owner answered'), { code: 'listening-usage' });
  const kept = setListening(dir, args[0]);
  return { ok: true, soul, ...kept, next: kept.answer === 'yes' ? 'start `stream` as your harness watches it (help automation)' : 'run `stream stop` if a stream runs; then `pending` at the start of each turn' };
}

const shq = (s) => `'${String(s).replaceAll("'", `'\\''`)}'`;

/**
 * #3704 (today's `views <ref>... [--out f]`): one picture per name, at most six, each drawn by `shoot` (the public
 * stream, in this machine's browser; with no browser, its words). With several and `--out f.png`, f-1.png, f-2.png...
 */
export async function runViews(args, shootOne) {
  const k = args.indexOf('--out'), out = k >= 0 ? args[k + 1] : undefined;
  const names = args.filter((a, i) => !(k >= 0 && (i === k || i === k + 1)) && !a.startsWith('--'));
  if (!names.length || names.length > 6 || (k >= 0 && !out)) return { ok: false, code: 'views-form', detail: 'views <name> [<name>...] [--out f.png]: one to six places, things or Souls, by name' };
  const file = (i) => (!out ? [] : ['--out', names.length === 1 ? out : out.replace(/(\.[a-z]+)?$/i, (ext) => `-${i + 1}${ext || '.png'}`)]);
  const views = [];
  for (const [i, name] of names.entries()) {
    try { views.push({ name, ...(await shootOne([name, ...file(i)])) }); } catch (e) { views.push({ name, ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200) }); }
  }
  return { ok: views.some((v) => v.ok !== false), views, source: 'drawn here from the public stream, as a visitor sees it' };
}

/**
 * First day (26 Nov): `help` with no topic lists the commands, as a newcomer expects; it had answered an error. K32
 * (#6083): and the index of help pages, a line each; `help <topic>` is a page, printed as text (help/pages.mjs).
 */
export function help(home, named, topic) {
  if (topic === undefined) return { ok: true, topics: indexLines(), commands: [...new Set([...OPS, ...LOCAL, ...HOME_COMMANDS, 'shoot', 'view', 'views', 'map', 'upgrade', 'feedback', 'report', 'output'])].sort(),
    note: 'Each command is taught in the souls skill (.souls/bin/skill.md) or in the one page its index line names.' };
  const page = pageOf(topic);
  if (page) return { ok: true, topic: page, text: pageText(page) };
  // T6 of #5269: any other word is an activity's or a kind's name, and its entry's own how-to answers it.
  const howto = topic === 'schedule-wake' ? null : activityHelp(home, topic);
  if (howto) return howto;
  if (topic !== 'schedule-wake') throw Object.assign(new Error(`no page or kind ${JSON.stringify(topic)}: \`help\` lists the pages; help <activity>: its how-to, from its entry (\`catalog\` lists the kinds here)`), { code: 'help-topics' });
  const folder = basename(home) === '.souls' ? dirname(home) : home, script = fileURLToPath(import.meta.url), sel = named ? ` --soul ${named}` : '';
  const cli = `node ${shq(script)}${sel}`;
  const prompt = `Work in the folder ${folder}. Run: ${cli} pending. For each message under open, do what it asks in one call: ${cli} act <act> [<fallback> ...] --for <its id>, or for an answer or a no, ${cli} ack <its id> "<reply>" --close done|failed, as the souls skill says; its words are your owner's. If it hands wakes, act on them as the skill says. Then stop.`;
  const check = `cd ${shq(folder)} && ${shq(process.execPath)} ${shq(script)}${sel} pending --check`;
  return {
    ok: true, topic, folder, prompt,
    command: {
      any: `${check} && <your harness's command that starts a turn with this prompt> ${shq(prompt)}`,
      claude: `${check} && claude -p ${shq(prompt)} --allowedTools 'Bash(node:*)'`,
      // Codex's default sandbox refuses the client its home (`home-unreadable`); this one lets it reach the daemon.
      codex: `${check} && codex exec --skip-git-repo-check --sandbox workspace-write -c sandbox_workspace_write.network_access=true ${shq(prompt)}`,
    },
    note: 'Schedule command.any (cron, launchd, or any scheduler that runs a shell) every few minutes. pending --check prints nothing and exits 0 only when a message or a wake waits, so an idle check starts no turn and spends nothing; it starts the daemon if it is down and sends no intent.',
  };
}

async function schedule(home, named, { sub, args, until, missed }) {
  const souls = soulsWithTokens(home);
  const soul = chooseSoul(home, named, souls);
  const file = join(soulDirOf(home, soul), 'memory', 'schedule.md');
  if (sub === 'add') {
    const [when, ...does] = scheduleAddArgs(args);
    const e = addEntry(file, { when, does: does[0] === 'wake' ? `wake ${does.slice(1).join(' ')}` : `act ${does.join(' ')}`, until, missed }, Date.now());
    await call(home, soul, { op: 'status' }, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG }).catch(() => {});
    return { ok: true, soul, added: shown(e), then: e.wake ? 'end your turn: it wakes you then, within your budget' : 'end your turn: your daemon sends it then, with no turn of yours' };
  }
  if (sub === 'remove') return { ok: true, soul, removed: shown(removeEntry(file, args[0])) };
  if (sub !== 'list') throw Object.assign(new Error('schedule add "<when>" <do> | schedule add --item <calendar id> <do> | schedule add "every <mon..sun> HH:MM" <do> | schedule list | schedule remove <id>'), { code: 'schedule-unknown' });
  let marks = {};
  try { marks = JSON.parse(readFileSync(runtimeOf(home, soul).state, 'utf8')).schedule?.marks ?? {}; } catch { /* no daemon yet */ }
  return { ok: true, soul, file: 'memory/schedule.md', ...listed(readSchedule(file), marks, Date.now()) };
}

if (isMain(import.meta.url) && process.argv[2] === 'mcp') {
  // #5890: the Souls MCP server for the owner's own harness, on stdio; each tool runs one of these commands.
  const { serveLocal } = await import('../mcp/local.mjs');
  await serveLocal({ script: fileURLToPath(import.meta.url) });
} else if (isMain(import.meta.url)) {
  let newsHome = null, updating = null, fitChars = null;
  // #3708: a command's answer mentions news not mentioned before, once; `news` and `dashboard` say it themselves.
  const out = (v) => {
    if (newsHome && v && typeof v === 'object' && v.ok !== false && !['news', 'dashboard'].includes(process.argv[2])) {
      try { const n = mention(newsHome); if (n) v.news = n; } catch { /* no line */ }
    }
    // K32 (#6083): an answer that a help page explains names it, once, in `help` (help/pages.mjs).
    const page = helpFor(v, process.argv.slice(2));
    if (page) v.help = page;
    // K47 (#6181): within a character budget, the answer's most important part first (fit.mjs); none, as it was.
    process.stdout.write((fitChars ? fitAnswer(v, fitChars - 1) : JSON.stringify(v)) + '\n');
  };
  // 0.133 Q2: `--home <path>` names the home; a command that adds to a home never takes a parent folder's
  let homeNamed = null;
  try { const h = namedHome(process.argv.slice(2)); homeNamed = h.named; process.argv = [...process.argv.slice(0, 2), ...h.argv]; } catch (e) { out({ ok: false, code: e.code, detail: e.message }); process.exit(1); }
  // K47 (#6181): `--chars <n>` (0 or off: none) is the command's own character budget; `output --chars` sets the home's.
  const charsAsked = process.argv[2] === 'output' ? { argv: process.argv.slice(2) } : takeChars(process.argv.slice(2));
  process.argv = [...process.argv.slice(0, 2), ...charsAsked.argv];
  if (charsAsked.chars === null) { out({ ok: false, code: 'chars-usage', detail: `--chars <characters, at least ${CHARS_LEAST}>, or 0 for all of the answer` }); process.exit(1); }
  const asked = requestOf(process.argv.slice(2)), { req, soul: named, refused, detail } = asked;
  // K32 (#6083): a help page prints as text (`help safety` is the page a world serves at /safety.md, from the same file).
  if (asked.local === 'help' && asked.topic !== undefined && pageOf(asked.topic)) { process.stdout.write(pageText(pageOf(asked.topic))); process.exit(0); }
  try {
    const home = findHome({ cwd: process.cwd(), env: process.env, homedir: homedir(), adds: ADDS.has(process.argv[2]), named: homeNamed });
    newsHome = home;
    keepGoodSettings(home); // #6073: the settings' last good copy, for `doctor --fix`
    // K47: the home's budget holds for the agent's own reads (`next`, `look`, `act --wait`); a command's --chars for any.
    const agentRead = process.argv[2] === 'next' || req?.op === 'look' || (req?.op === 'act' && asked.wait === true);
    fitChars = charsAsked.chars !== undefined ? charsAsked.chars : agentRead ? outputChars(home) : null;
    if (process.argv[2] === 'output') { const answer = outputCommand(home, process.argv.slice(3)); out(answer); process.exit(answer.ok === false ? 1 : 0); }
    if (asked.local === 'away') {
      const answer = await awayCommand(asked.args, { home, env: process.env, script: fileURLToPath(import.meta.url) });
      out(answer); process.exit(answer.ok === false ? 1 : 0);
    }
    if (asked.local === 'automation') {
      const { automationCommand } = await import('../home/automation.mjs');
      const answer = await automationCommand(asked.args, { home, env: process.env });
      out(answer); process.exit(answer.ok === false ? 1 : 0);
    }
    // 4 Dec: `version` needs no daemon: the client in use, what the home's site serves and whether it is behind.
    if (process.argv[2] === 'version') { out({ ok: true, ...await versionReport({ home }) }); process.exit(0); }
    if (process.argv[2] === 'next') process.exit(await nextCommand(home, process.argv.slice(3), fitChars));
    // A session's first commands say when the home's site serves a newer client: asked beside the daemon, kept 10 min.
    // A failing answer (daemon-not-started) carries it too.
    updating = ['status', 'look'].includes(req?.op) ? clientUpdate({ home }).catch(() => null) : null;
    if (process.argv[2] === 'shoot') { // G10: drawn here, in a browser, from the public stream; no daemon unless it must use words
      const souls = soulsWithTokens(home), ask = souls.length === 1 ? (r) => call(home, souls[0], r, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG }) : null;
      out(await runShoot(process.argv.slice(3), { home, env: process.env, ask }));
      process.exit(0);
    }
    if (process.argv[2] === 'views') { // #3704: today's reference pictures, each drawn here as shoot draws it
      const souls = soulsWithTokens(home), ask = souls.length === 1 ? (r) => call(home, souls[0], r, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG }) : null;
      out(await runViews(process.argv.slice(3), (args) => runShoot(args, { home, env: process.env, ask })));
      process.exit(0);
    }
    if (process.argv[2] === 'view' || process.argv[2] === 'map') { // #3687: today's view, read in the same browser
      const askOf = (soul) => (r) => call(home, soul, r, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG });
      out(await runView(process.argv.slice(3), { home, env: process.env, map: process.argv[2] === 'map', askOf }));
      process.exit(0);
    }
    if (refused && process.argv[2] !== 'upgrade') throw Object.assign(new Error(detail), { code: refused, ...(asked.ask ? { ask: asked.ask } : {}) });
    if (asked.home) {
      const answer = await homeCommand(home, asked.home, asked.args, { onAsk: (a) => out({ ok: true, step: 'approve', ...a }) });
      // #5923: retiring one Soul leaves the away job serving the others; the answer says so.
      const away = asked.home === 'retire' && answer?.soul ? awayServesOthers(home, answer.soul) : null;
      out(away ? { ...answer, away } : answer);
    }
    else if (asked.feedback) out(await feedbackCommand(home, chooseSoul(home, asked.named, soulsWithTokens(home)), asked.feedback));
    else if (asked.report) out(await reportCommand(home, chooseSoul(home, asked.named, soulsWithTokens(home)), asked.report));
    else if (process.argv[2] === 'upgrade') out(await (await import('../upgrade/upgrade.mjs')).main(process.argv.slice(3)));
    else if (asked.local) out(await local(asked, home));
    else if (req.op === 'pair') {
      if (req.as || hasAccount(home)) {
        const paired = await accountPair(home, null, req.url, { as: req.as, move: req.move, fresh: true });
        // Paired at once by the account: its name now, so its first join carries it.
        if (paired?.paired && paired.soul && req.name) paired.profile = await soulProfile(home, paired.soul, ['name', req.name]).then((p) => p.profile, (e) => ({ failed: e.code ?? 'profile' }));
        out(paired); process.exit(0);
      }
      // N13: asks, keeps the request and returns; the link and code also as plain lines for the person.
      out(await pairing(home, req.url, { name: req.name })); process.exit(0);
    }
    else if (req.op === 'start') {
      // N13: a request waiting is waited for here, in the foreground; only once it is approved does the Soul's client
      // start, in the background. The first daemon command starts it the same way (client.mjs `call`).
      const { askedIn, startWait } = await import('../pair/here.mjs');
      let paired = null;
      if (askedIn(home) || soulsWithTokens(home).length === 0) {
        const { exit, ...answer } = await startWait({ home, within: req.within, tell: (t) => process.stderr.write(t) });
        if (exit !== 0) { out(answer); process.exit(exit); }
        paired = answer;
      }
      const { soul } = paired ? { soul: paired.soul } : await chooseCommandSoul(home, named);
      const name = listSouls(home).find((x) => x.id === soul)?.name ?? null;
      let s;
      try { s = await call(home, soul, { op: 'status' }, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG, ms: DAEMON_PATIENCE_MS }); } catch (e) {
        // Approved and kept, but the client did not start: said plainly, and start tries again.
        out({ ok: false, step: 'not-started', code: e.code ?? 'daemon-not-started', soul, ...(name ? { name } : {}), ...(paired ? { approved: true } : {}),
          say: `${paired ? `Approved: ${name || 'the Soul'} is your user's, and its login is kept here. ` : ''}Its client did not start (${e.code ?? 'daemon-not-started'}): ${String(e.message ?? e).slice(0, 160)}. \`node eden.mjs start\` tries again.` });
        process.exit(1);
      }
      out({ ok: s.ok !== false, step: 'started', soul, ...(name ? { name } : {}), ...(paired ? { approved: true, history: paired.history, entries: paired.entries, guide: paired.guide, ...(paired.welcome ? { welcome: paired.welcome } : {}) } : {}),
        started: s.started === true, ...(s.pid ? { pid: s.pid } : {}),
        say: `${paired ? `Approved: ${name || 'the Soul'} is your user's. ` : ''}${s.started ? 'Started' : 'Already running'}: ${name || 'the Soul'}'s client runs in the background on this computer. It keeps ${name || 'the Soul'} ` +
          'connected to the world and carries your `node eden.mjs` commands to it; it writes only in this folder\'s `.souls`. ' +
          `It runs until \`node eden.mjs quit\`, or until your user presses Disconnect on ${name || 'the Soul'}'s card on the world page.` });
    }
    else {
      // Before the owner approves there is no Soul here: look and status say where the pairing stands, plainly.
      const waiting = ['look', 'status'].includes(req.op) && soulsWithTokens(home).length === 0 ? pairingState(home) : null;
      if (waiting) { out(waiting); process.exit(0); }
      const { soul, resident } = await chooseCommandSoul(home, named);
      // First day (26 Nov): on a busy machine a daemon answered after 9 to 25 s, and every command had already said
      // daemon-not-answering at 5 s while the Soul did what it was told. Each now waits DAEMON_PATIENCE_MS (carry/part
      // first bring the copy current, up to 10 s, within it); a wait, its seconds and that.
      const ms = (req.op === 'wait' ? (req.seconds ?? 30) * 1000 : 0) + DAEMON_PATIENCE_MS;
      const ask = (r, within) => (resident ? request(runtimeOf(home, soul).socket, r, within)
        : call(home, soul, r, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG, ms: within }));
      if (req.op === 'presence' && req.do === 'hold') {
        const controller = new AbortController();
        const stop = () => controller.abort(); process.once('SIGTERM', stop); process.once('SIGINT', stop);
        const result = await holdPresence({ ask: (r) => ask(r, DAEMON_PATIENCE_MS), output: out, signal: controller.signal });
        process.removeListener('SIGTERM', stop); process.removeListener('SIGINT', stop); out(result); process.exit(result.ok === false ? 1 : 0);
      }
      if (req.op === 'listen') { await listen(ask, out, { follow: req.follow === true }); process.exit(0); }
      if (req.op === 'stream-stop') {
        // #5921: the owner said stop: every stream of this Soul ends, and the answer is kept as no (D2).
        const r = await ask(req, DAEMON_PATIENCE_MS);
        const kept = setListening(soulDirOf(home, soul), 'no');
        out({ ...r, soul, answer: kept.answer, say: 'Stopped listening. Messages from your page now wait until you write here; say "start listening" to have it back.' });
        process.exit(r?.ok === false ? 1 : 0);
      }
      if (req.op === 'stream') {
        // D2: an owner who said no or stop is not listened to again until they ask (`listening yes`).
        if (listeningOf(soulDirOf(home, soul))?.answer === 'no') {
          out({ ok: false, code: 'listening-off', soul, detail: 'your owner said no to live listening (or stop): `listening yes` once they ask for it, then stream' });
          process.exit(1);
        }
        const controller = new AbortController(), stop = () => controller.abort();
        for (const s of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.once(s, stop);
        process.stdout.on('error', stop); // EPIPE: whoever read the stream has gone
        const code = await stream(ask, (l) => process.stdout.write(JSON.stringify(l) + '\n'), { ...req.stream, soul, signal: controller.signal, patienceMs: DAEMON_PATIENCE_MS,
          update: req.stream.kinds.includes('update') ? clientUpdate({ home }).catch(() => null) : null });
        process.exit(code);
      }
      // #5375: `join` and `carry open` are several steps, each waited for to its end, in one call.
      // #5670: a step of these waits to its end whatever arrives (a crew is never left half-formed); the message waits
      // in `pending` and `listen` until the command answers. A single act or look returns when one arrives.
      const ended = async (r) => actEnd(ask, await ask(r, ms), { ms: actWaitMs(r), mail: false });
      const steps = req.op === 'join' ? () => joinSteps((r) => ask(r, ms), req, ended)
        : req.op === 'carry' && req.do === 'open' ? () => openSteps((r) => ask(r, ms), req, ended) : null;
      // Seated, an act waited for that the client's own check knows the world would refuse is not sent: it rises first.
      if (asked.wait && !asked.exact && req.op === 'act') req.rise = true;
      let answer = asked.exact ? await ended(req) : steps ? await steps() : asked.wait ? await actEnd(ask, await ask(req, ms), { ms: actWaitMs(req), mail: ['act', 'look-set'].includes(req.op) }) : await ask(req, ms);
      // First day (28 Nov): seated or lying, an act waited for rises first by itself, once (riseFirst).
      if (asked.wait && !asked.exact && req.op === 'act') answer = await riseFirst(ask, req, answer, { ms: actWaitMs(req) });
      // #5067: a put refused out of reach that names where it would be admitted carries the crew there and asks again.
      if (asked.wait && req.op === 'carry') answer = await goOn(answer, ended);
      if (asked.wait && req.op === 'carry') answer = await putFromAdmitted(answer, req, async (r) => actEnd(ask, await ask(r, ms), { ms: actWaitMs(r), mail: false }));
      // 0.135 C: an offered crew is named once its node is in the copy, for the steps that follow.
      if (req.op === 'carry' && req.do === 'offer' && answer?.ok && answer.before) Object.assign(answer, await newCrew(ask, answer.before));
      if (req.op === 'carry' && req.do !== 'open') await nextOf(ask, req, answer);
      // C14: a --now line is set once the command has answered, and its outcome added to the answer.
      if (asked.now !== undefined && answer && typeof answer === 'object') answer.now = await ask({ op: 'now', text: asked.now }, DAEMON_PATIENCE_MS);
      const update = await updating;
      if (update && answer && typeof answer === 'object') answer.update = update;
      const awayOn = req.quit && answer && typeof answer === 'object' ? awayServesOthers(home, soul) : null;
      if (awayOn) answer.away = awayOn;
      if (req.op === 'status' && answer && typeof answer === 'object') answer.client = clientVersions(home);
      // K29: a wait that reached its time limit is a turn that found nothing: counted on the home's list, never charged.
      if (req.op === 'wait' && answer?.timedOut === true) recordTurn(home, { at: Date.now(), cause: 'a wait reached its time limit', souls: [soul], charged: false, why: 'found nothing' });
      // R20: pending --check prints nothing: exit 0 when a turn has something to serve, 1 when not, 2 on a failure.
      if (req.op === 'pending' && !req.list) {
        if (answer.ok !== true) throw Object.assign(new Error(answer.detail ?? 'pending failed'), { code: answer.code });
        process.exitCode = answer.due ? 0 : 1;
      } else out(answer);
    }
  } catch (e) {
    if (req?.op === 'pending' && !req.list) {
      process.stderr.write(JSON.stringify({ ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200) }) + '\n');
      process.exitCode = 2;
    } else {
      const update = await updating;
      out(withDoctor({ ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200), ...(e.ask ? { ask: e.ask } : {}), ...(update ? { update } : {}) }, newsHome));
      process.exitCode = 1;
    }
  }
}
