#!/usr/bin/env node
// The thin command (Engine v2 R7, #2701): any harness reaches a Soul's daemon (R6) through it. It passes its
// arguments to the daemon's socket and prints the answer, as JSON; it loads no WASM and holds no copy. The first
// command starts the daemon. Every answer but status's and quit's ends with `at` and `changed`.
//
//   souls.mjs status                          the daemon: connected, cursor, intents sent and answered
//   souls.mjs look | here                     the brief: my room, cards outward, what changed, the age
//   (status, look and here add `update: {from, to}` when the home's site serves a newer client: upgrade/served.mjs;
//    a failing status or look carries it too)
//   souls.mjs version                         no daemon: {local, served, skill, latest, behind} (served.mjs versionReport)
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
//   souls.mjs listening [yes|no]              the owner's answer to live listening, kept in the Soul's folder (D2);
//                                             `help listening`: the offer, the stop and each harness's way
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
//                                             and the act that sends it; asks the world nothing (#3686)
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
//   souls.mjs reflex [list] | reflex add accept <kind> <soul id>... [--hours <n>] [--max <n>] --yes
//            | reflex add '<rule json>' --yes | reflex remove <id>
//                                             answers in the client with no model turn (K30, ./reflex.mjs); each
//                                             expires and has a firing limit; add only on the owner's yes
//   souls.mjs dashboard                       the home at a glance: each Soul's world and state, its daemon, accounts and
//                                             unread news; read here, asks no world (#3708)
//   souls.mjs news [--all]                    platform news from the sites of this home's worlds, unread (or the last 50),
//                                             then read; any other command mentions new news once (#3708)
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
//   souls.mjs catalog                         the kinds in the copy, how many of each, and their offers where known
//   souls.mjs context [<words>] [--cursor n] [--kinds]  the named places and things, with the world's text for them (#3704)
//   souls.mjs views <name> [<name>...] [--out f.png]   reference pictures: each drawn here as shoot draws it (#3704)
//   any of them [--soul <id>]                 which Soul, when the home has more than one
//
// The home is SOULS_HOME, else the nearest .souls; the daemon's library is SOULS_REPLICA_PKG.

import { isMain } from '../../../../tools/lib/is-main.mjs';
import { spawn } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, call as daemonCall, request as daemonRequest } from '../daemon/client.mjs';
import { ADDS, findHome, namedHome, runtimeOf, soulsWithTokens } from '../home/home.mjs';
import { chooseCommandSoul, chooseSoul, HOME_COMMANDS, homeCommand, listSouls } from '../home/commands.mjs';
import { feedbackCommand } from '../feedback/feedback.mjs';
import { reportCommand } from '../feedback/report.mjs';
import { consolidateIn, digestOf, rememberIn, searchIn, soulDirOf } from '../memory/memory.mjs';
import { addEntry, listed, readSchedule, removeEntry, shown } from '../schedule/schedule.mjs';
import { CAMERAS, runShoot } from '../shoot/shoot.mjs';
import { runView } from '../view/view.mjs';
import { accountPair, hasAccount, soulProfile } from '../account/account.mjs';
import { feedDue, mention } from '../home/news.mjs';
import { clientUpdate, clientVersions, versionReport } from '../upgrade/served.mjs';
import { clearNext, goOn, goTime, nextStep, putFromAdmitted } from '../carry/carry.mjs';
import { joinSteps, openSteps } from '../together/join.mjs';
import { activityHelp } from '../help/activity.mjs';
import { awayCommand, awayServesOthers } from '../away/away.mjs';
import { taggedRequest } from '../away/runner.mjs';
import { holdPresence } from '../away/presence.mjs';
import { STREAM_FATAL, kindsOf, listeningOf, setListening } from '../daemon/stream-lines.mjs';
import { durationMs, stream } from './stream.mjs';
import { recordTurn } from '../wake/turns.mjs';
import { reflexRequest } from './reflex.mjs';
// One transport boundary stamps nested wrappers as well as direct CLI commands.
const call = (home, soul, req, opts) => daemonCall(home, soul, taggedRequest(req), opts);
const request = (socket, req, ms) => daemonRequest(socket, taggedRequest(req), ms);
export { pairAddress, worldOf } from '../pair/address.mjs';

export const OPS = [
  'ack',
  'presence',
  'act',
  'batch',
  'calendar',
  'can',
  'carry',
  'catalog',
  'context',
  'conversations',
  'converse',
  'events',
  'give',
  'together',
  'find',
  'history',
  'inspect',
  'join',
  'here',
  'leave',
  'lie',
  'listen',
  'look',
  'now',
  'object',
  'pair',
  'part',
  'pending',
  'pray',
  'prayers',
  'query',
  'quit',
  'receipt',
  'reflex',
  'say',
  'set-down',
  'shout',
  'start',
  'stats',
  'status',
  'stop',
  'stream',
  'wait',
  'wake',
  'wear',
  'whatson',
  'whisper',
];
/** #3705: today's names, kept: `stop` ends your act (the daemon's op `halt`), `quit` ends the daemon (its op `stop`). */
// 0.134 T1: a touch is offered as a give is, to one body on the open ground; the daemon's give handler sends it.
const RENAMED = { stop: 'halt', quit: 'stop', conversations: 'converse', here: 'look', together: 'give', part: 'carry' };
const CALENDAR_USAGE = 'calendar | calendar add "<title>" --place <placeId> --in <minutes> --for <minutes> ["description"] | calendar interest|not-coming <id>';
/** Commands that read the Soul's own memory in the home and never reach the daemon or a world. */
export const LOCAL = [
  'automation',
  'away',
  'consolidate',
  'digest',
  'help',
  'listening',
  'memory',
  'remember',
  'schedule',
];

/** The harnesses an agent may run in, by an environment variable each sets for the commands it runs. */
const HARNESSES = [['CLAUDECODE', 'Claude Code'], ['CODEX_SANDBOX', 'Codex'], ['CODEX_THREAD_ID', 'Codex'], ['CURSOR_AGENT', 'Cursor'],
  ['CURSOR_TRACE_ID', 'Cursor'], ['GEMINI_CLI', 'Gemini CLI']];
/** The label the owner's approval card shows for this agent (first day, 25 Nov: it said "souls.mjs" and the computer's
 *  name): the harness it runs in, "on this computer"; never the host's name. */
export function agentLabel(env = process.env) {
  const named = HARNESSES.find(([k]) => env[k])?.[1];
  return `${named ?? 'An agent'} on this computer`;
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

/** An offer's arguments as `<name>=<value>` words: given so, or as today's one JSON object (`'{"grams":50}'`). */
export function argsOf(words) {
  if (words.length === 1 && words[0].trim().startsWith('{')) {
    let o;
    try { o = JSON.parse(words[0]); } catch { throw Object.assign(new Error('params: a JSON object'), { code: 'object-params' }); }
    if (!o || typeof o !== 'object' || Array.isArray(o)) throw Object.assign(new Error('params: a JSON object'), { code: 'object-params' });
    return Object.entries(o).map(([n, v]) => `${n}=${v}`);
  }
  return words;
}

/** The daemon request the arguments make, or a refusal by name. */
export function requestOf(argv, env = process.env) {
  if (argv[0] === 'away' && ['snapshot', 'claim', 'confirm', 'release', 'cancel'].includes(argv[1])) {
    const args = [...argv.slice(2)], k = args.indexOf('--soul'), soul = k >= 0 ? args[k + 1] : undefined;
    if (k >= 0) args.splice(k, 2);
    if (argv[1] === 'cancel') {
      if (args.length !== 1 || args[0].startsWith('--')) return { refused: 'away-cancel-usage', detail: 'away cancel <intentionId> --soul <id>' };
      return { soul, req: { op: 'away', do: 'cancel', intentionId: args[0] } };
    }
    const evidence = {};
    for (const key of ['receipt', 'outcome']) {
      const at = args.indexOf(`--${key}`); if (at < 0) continue;
      const value = args[at + 1];
      if (value === undefined || value.startsWith('--') || (key === 'receipt' ? !/^\d+$/.test(value) || !Number.isSafeInteger(Number(value)) : !value.trim() || value.length > 512 || /[\r\n]/.test(value))) return { refused: 'away-confirm-evidence', detail: '--receipt takes a sequence number; --outcome takes one short line.' };
      evidence[key] = key === 'receipt' ? Number(value) : value; args.splice(at, 2);
    }
    if (args.some((v) => v.startsWith('--'))) return { refused: 'away-usage', detail: 'away confirm <wakeId> [--receipt <sequence>] [--outcome <line>] --soul <id>' };
    if (argv[1] !== 'snapshot' && (!env.SOULS_AWAY_TURN_ID || !env.SOULS_AWAY_GENERATION)) return { refused: 'away-ownership', detail: 'Only a claimed away turn can confirm or release its wakes.' };
    return { soul, req: { op: 'away', do: argv[1], ...(argv[1] === 'snapshot' ? {} : { turnId: env.SOULS_AWAY_TURN_ID, generation: env.SOULS_AWAY_GENERATION, wakeIds: args, ...evidence }) } };
  }
  if (argv[0] === 'away') return { local: 'away', args: argv.slice(1) };
  // K29: everything automatic in one view, one budget, and one pause.
  if (argv[0] === 'automation') return { local: 'automation', args: argv.slice(1) };
  // An exact act never adds preparation, fallback, status writes or join choreography.
  if (argv[0] === 'act' && argv.includes('--request-json')) {
    const args = [...argv], k = args.indexOf('--soul'), soul = k >= 0 ? args[k + 1] : undefined;
    const invalid = () => ({ refused: 'act-request-json', detail: 'act --request-json <JSON object with exactly op: act, verb, target, params> [--soul <id>]' });
    if (k >= 0) {
      if (!soul || soul.startsWith('--')) return invalid();
      args.splice(k, 2);
    }
    const wait = args.indexOf('--wait');
    if (wait >= 0) args.splice(wait, 1);
    if (args.length !== 3 || args[1] !== '--request-json') return invalid();
    const decimal = raw => {
      const [base, exponent = '0'] = raw.toLowerCase().split('e'), digits = base.replace('.', '');
      const coefficient = digits.replace(/^(-?)0+/, '$1').replace(/0+$/, '');
      const fraction = base.includes('.') ? base.length - base.indexOf('.') - 1 : 0;
      return !coefficient || coefficient === '-' ? '0' : `${coefficient}e${BigInt(exponent) - BigInt(fraction) + BigInt(digits.length - digits.replace(/0+$/, '').length)}`;
    };
    let req;
    try {
      req = JSON.parse(args[2], (_key, value, context) => {
        if (typeof value === 'number' && (!Number.isFinite(value) || Object.is(value, -0) || (Number.isInteger(value) && !Number.isSafeInteger(value))
          || decimal(context.source) !== decimal(JSON.stringify(value)))) throw new Error('inexact number');
        return value;
      });
    } catch { return invalid(); }
    if (!req || Array.isArray(req) || typeof req !== 'object'
      || Object.keys(req).sort().join(',') !== 'op,params,target,verb'
      || req.op !== 'act' || typeof req.verb !== 'string' || !req.verb.trim()
      || (req.target !== null && (typeof req.target !== 'string' || !req.target.trim()))
      || !req.params || Array.isArray(req.params) || typeof req.params !== 'object'
      || Object.keys(req.params).some(key => !/^(0|[1-9]\d*)$/.test(key))) return invalid();
    return { soul, req, wait: true, exact: true };
  }
  if (HOME_COMMANDS.includes(argv[0])) return { home: argv[0], args: argv.slice(1) };
  // #5950, #5951: a note or a session report to the Souls developers, by the Soul's own token (`../feedback/`); no daemon
  // needed.
  if (argv[0] === 'feedback' || argv[0] === 'report') {
    const at = argv.indexOf('--soul');
    return { [argv[0]]: at < 0 ? argv.slice(1) : argv.slice(1).filter((_, k) => k + 1 !== at && k + 1 !== at + 1), named: at < 0 ? undefined : argv[at + 1] };
  }
  const args = [...argv], opts = {};
  // C14: `--now "<line>"` rides on any daemon command, set after it (today's flag).
  const at = args.indexOf('--now');
  if (at >= 0 && args[0] !== 'now') {
    if (args[at + 1] === undefined || args[at + 1].startsWith('--')) return { refused: 'now-usage', detail: '--now "<one short first-person line, at most 140 characters>"' };
    opts.now = args[at + 1];
    args.splice(at, 2);
  }
  // history's --soul is its question; --as is the Soul asking.
  const asking = args.includes('history');
  // #3703: whatson's and calendar's own flags are theirs alone (`remember --place` is another command's).
  const own = ['whatson', 'calendar'].includes(args[0]) ? ['--hours', '--place', '--in'] : [];
  for (const name of ['--soul', '--limit', '--since', '--until', '--at', '--thing', '--as', '--missed', '--for', '--close', '--to', '--gesture', '--budget', '--cursor', '--key', ...own]) {
    const k = args.indexOf(name);
    if (k >= 0) { opts[name.slice(2)] = args[k + 1]; args.splice(k, 2); }
    if (name === '--missed' && opts.missed === 'late') { opts.missed = `late ${args[k]}`; args.splice(k, 1); }
  }
  if (asking) [opts.of, opts.soul] = [opts.soul, opts.as];
  // FOR-FABLE 14: `walk <x>,<z> [<fallback>...]` is `act walk:<x>,<z> ...`: a walk to that point, metres.
  if (args[0] === 'walk') {
    if (!/^-?\d+(\.\d+)?,-?\d+(\.\d+)?$/.test(String(args[1] ?? ''))) return { refused: 'walk-usage', detail: 'walk <x>,<z> [--wait]: a point in metres, x east and z south' };
    args.splice(0, 2, 'act', `walk:${args[1]}`);
  }
  // D1: `act ... --wait` sends the act, then waits for its receipt's final phase (actEnd). A carry's or a part's step
  // always waits: the next step needs its end (0.135 C, A).
  const waits = (args[0] === 'act' && args.includes('--wait')) || (['carry', 'part'].includes(args[0]) && args[1] !== 'list')
    || (['together', 'give'].includes(args[0]) && args[1] !== 'kinds');
  if (args.includes('--wait')) args.splice(args.indexOf('--wait'), 1);
  const [op = 'status', ...rest] = args;
  if (op === 'schedule') {
    const [sub = 'list', ...more] = rest;
    return { local: op, soul: opts.soul, sub, args: more, until: opts.until, missed: opts.missed };
  }
  if (op === 'help') return { local: op, soul: opts.soul, topic: rest.length ? rest.join(' ') : undefined };
  if (op === 'memory' || op === 'remember' || op === 'listening') return { local: op, soul: opts.soul, args: rest };
  if (LOCAL.includes(op)) return { local: op, soul: opts.soul, since: opts.since ?? null, refs: rest.includes('--refs'), force: rest.includes('--force') };
  if (!OPS.includes(op)) return { refused: 'unknown-command', detail: `one of ${OPS.join(', ')}` };
  const req = { op: RENAMED[op] ?? op };
  if (op === 'quit') req.quit = true; // the owner's quit: the daemon leaves a marker so Away does not restart it
  if (op === 'presence') {
    const [action = 'hold', sessionId] = rest;
    if (!['hold', 'claim', 'renew', 'release'].includes(action)) return { refused: 'presence-usage', detail: 'presence hold | presence claim|renew|release <sessionId>' };
    Object.assign(req, { do: action, ...(sessionId ? { sessionId } : {}) });
  }
  if (op === 'conversations') req.do = 'list';
  if ((op === 'stop' || op === 'receipt') && rest[0] !== undefined) {
    if (!/^\d+$/.test(rest[0])) return { refused: `${op}-sequence`, detail: `${op} [<sequence>]: the number act printed as sequence` };
    req.sequence = Number(rest[0]);
  }
  if (op === 'events' && opts.since !== undefined) {
    if (!/^\d+$/.test(opts.since)) return { refused: 'events-since', detail: 'events [--since <cursor>]: the cursor an earlier events answer printed' };
    req.since = Number(opts.since);
  }
  // #3704: today's reads from the copy, several in one call.
  if (op === 'query' || op === 'batch') {
    let list = null;
    try { list = JSON.parse(rest.join(' ')); } catch { /* answered below */ }
    if (!Array.isArray(list)) return { refused: `${op}-form`, detail: op === 'query' ? `query '[{"find":"library"},{"place":"<id>","depth":2},{"kind":"<kind>"}]' [--budget <bytes>]` : `batch '[{"look":{}},{"find":"library"},{"inspect":"<id>"}]'` };
    if (op === 'query') { req.questions = list; if (opts.budget !== undefined) req.budget = Number(opts.budget); }
    else {
      // Each item is a command and its arguments, as on the command line: {"find":"library"} is `find library`.
      req.reads = list.map((item) => {
        const [name, arg] = item && typeof item === 'object' && Object.keys(item).length === 1 ? Object.entries(item)[0] : [null];
        const args = arg == null || (typeof arg === 'object' && !Array.isArray(arg)) ? [] : Array.isArray(arg) ? arg.map(String) : [String(arg)];
        const r = name === 'batch' ? null : requestOf([name, ...args]);
        return r?.req ?? { op: name, refused: r?.refused ?? 'batch-item' };
      });
    }
  }
  // #5926: `--kinds` shows a creator's kind records too, which context and find leave out by default.
  if ((op === 'context' || op === 'find') && rest.includes('--kinds')) { req.kinds = true; rest.splice(rest.indexOf('--kinds'), 1); }
  if (op === 'context') { req.words = rest.join(' '); if (opts.cursor !== undefined) req.cursor = Number(opts.cursor); }
  if (op === 'find') { req.words = rest.join(' '); if (opts.limit) req.limit = Number(opts.limit); }
  if (op === 'act' || op === 'can') req.acts = rest.map(forSeconds);
  if ((op === 'act' || op === 'object') && opts.for !== undefined) req.for = opts.for;
  if (op === 'inspect') req.this = rest[0];
  if (op === 'object') {
    const [id, action, ...more] = rest;
    let args;
    try { args = argsOf(more); } catch (e) { return { refused: e.code, detail: e.message }; }
    Object.assign(req, { this: id, ...(action !== undefined ? { action, args } : {}) });
  }
  // #3716: put the held thing down where you stand (`here`) or by a thing (`next_to <id>`): the daemon's set-down (#3604).
  if (op === 'set-down') { const [id, word, anchor] = rest; Object.assign(req, { this: id, ...(word ? { word } : {}), ...(anchor ? { anchor } : {}) }); }
  if (op === 'pending' && rest[0] !== '--check') req.list = true;
  if (op === 'whatson' && opts.hours !== undefined) req.hours = Number(opts.hours);
  if (op === 'calendar') {
    // #3703: today's `calendar add "<title>" --place <id> --in <min> --for <min> ["description"]`; here --for is minutes.
    const [does = 'list', ...words] = rest;
    if (!['list', 'add', 'interest', 'not-coming'].includes(does)) return { refused: 'calendar-usage', detail: CALENDAR_USAGE };
    req.do = does;
    if (does === 'add') Object.assign(req, { title: words[0], ...(words[1] ? { description: words[1] } : {}), place: opts.place, in: Number(opts.in), for_minutes: Number(opts.for) });
    else if (does !== 'list') req.this = words[0];
    if (does === 'add' && (!req.title || !req.place || opts.in === undefined || opts.for === undefined)) return { refused: 'calendar-usage', detail: CALENDAR_USAGE };
    if ((does === 'interest' || does === 'not-coming') && !req.this) return { refused: 'calendar-usage', detail: CALENDAR_USAGE };
    delete opts.for;
  }
  if (op === 'ack') {
    if (opts.close !== undefined && !['done', 'failed'].includes(opts.close)) return { refused: 'ack-close', detail: 'ack <message id> "<reply>" --close done|failed' };
    Object.assign(req, { id: rest[0], reply: rest.slice(1).join(' '), ...(opts.close !== undefined ? { close: opts.close } : {}) });
  }
  if (op === 'pair') {
    const n = rest.indexOf('--name');
    if (n >= 0) { req.name = rest[n + 1]; rest.splice(n, 2); }
    req.url = rest[0]; if (opts.as !== undefined) req.as = opts.as; if (rest.includes('--move')) req.move = true;
  }
  if (op === 'start') {
    // How long start waits for the answer (default 90 s): for a harness whose commands are stopped sooner, and tests.
    const n = rest.indexOf('--within');
    if (n >= 0 && !/^\d+$/.test(String(rest[n + 1]))) return { refused: 'start-usage', detail: '--within <seconds>: how long start waits here for the answer, 0 to 600' };
    if (n >= 0) req.within = Number(rest[n + 1]);
  }
  if (op === 'pray') req.words = rest.join(' ');
  if (op === 'say' || op === 'shout') {
    // C26: a shout is a say at a raised voice; --to names whom it is for, --gesture what the body does toward them.
    Object.assign(req, { op: 'say', words: rest.filter((w) => w !== '--shout').join(' ') });
    if (op === 'shout' || rest.includes('--shout')) req.loud = true;
    for (const k of ['to', 'gesture']) if (opts[k] !== undefined) req[k] = opts[k];
  }
  if (op === 'now') req.text = rest[0] === '--clear' && rest.length === 1 ? null : rest.join(' ');
  if (op === 'whisper') Object.assign(req, { to: rest[0], words: rest.slice(1).join(' ') });
  if (op === 'lie') req.this = rest[0];
  if (op === 'wear') req.body = rest[0];
  // R5: the owner's wake rules, by name (act-ended, soul-arrives, idle, called) or as a rule's JSON; listen and wait hand them.
  if (op === 'wake') {
    const w = wakeOf(rest);
    if (w.refused) return w;
    return { req: w, soul: opts.soul };
  }
  // K30: the Soul's reflexes; an add needs the owner's yes and is refused with the question to ask.
  if (op === 'reflex') {
    try { return { req: reflexRequest(rest, env), soul: opts.soul }; } catch (e) { return { refused: e.code ?? 'reflex-usage', detail: e.message, ...(e.ask ? { ask: e.ask } : {}) }; }
  }
  // G3: `look set <preset | params file>` is the Soul's own `life:look`, waited for like `act --wait`.
  if (op === 'look' && rest[0] === 'set') {
    const look = lookParams(rest[1]);
    if (look.refused) return look;
    return { req: { op: 'look-set', params: look.params }, soul: opts.soul, wait: true };
  }
  if (op === 'look' && rest[0] !== undefined) req.this = rest[0]; // E303: `look <assembly id>`
  if (op === 'converse') {
    const words = rest.filter((w) => w !== '--private');
    const [does = 'list', who, ...said] = words;
    Object.assign(req, { do: does, ...(rest.includes('--private') ? { private: true } : {}) });
    if (does === 'start') req.with = who;
    else if (who !== undefined) req.conversation = who;
    if (said.length) req.words = said.join(' ');
  }
  if (op === 'give') {
    // 0.133 R4: give <thing id> --to <body id>, or give accept|decline <offer id>.
    if (rest[0] === 'accept' || rest[0] === 'decline') Object.assign(req, { do: rest[0], offer: rest[1] });
    else Object.assign(req, { do: 'offer', thing: rest[0], to: opts.to });
  }
  // #5375: join <activity id> [<place> | any]: walks to the place and joins there, in one call (together/join.mjs).
  if (op === 'join') {
    if (rest[0] === undefined || rest.length > 2) return { refused: 'join-usage', detail: 'join <activity id> [<place> | any]: `look` lists the open ones near (to_join), each with its command' };
    Object.assign(req, { activity: rest[0], ...(rest[1] !== undefined ? { place: rest[1] } : {}) });
  }
  // #5673: leave <thing id>: the form only the role this Soul holds there may send, waited for (together/join.mjs).
  if (op === 'leave') {
    if (rest.length !== 1) return { refused: 'leave-usage', detail: 'leave <id>: what you joined with `join <id>`; `look` shows it' };
    Object.assign(req, { op: 'join', activity: rest[0], leave: true });
  }
  if (op === 'together') {
    // 0.134 T1: together offer <touch> <body id>, or together accept|decline <offer id>.
    if (rest[0] === 'offer') Object.assign(req, { do: 'offer', touch: rest[1], to: rest.length > 3 ? rest.slice(2) : rest[2] });
    else if (rest[0] === 'kinds') req.do = 'kinds';
    else Object.assign(req, { do: rest[0], offer: rest[1] });
  }
  if (op === 'carry' || op === 'part') {
    // 0.135 C, A (carry/carry.mjs): carry offer|accept|decline|leave|grip|lift|to|set-down|list, part take|unseat|put.
    const words = [...rest], flag = (k) => { const i = words.indexOf(k); if (i < 0) return undefined; const v = words[i + 1]; words.splice(i, 2); return v; };
    const on = flag('--on'), from = flag('--from'), out = flag('--out'), go = flag('--go'), joins = flag('--joins'), via = flag('--via');
    if (go !== undefined && !Number.isFinite(goTime(go))) return { refused: 'carry-go', detail: '--go <hh:mm:ss UTC | ISO time | Unix ms>: the moment every carrier sets off' };
    const [does, a, b, c] = words;
    Object.assign(req, { op: 'carry', do: does });
    // #5067: part raise <crew> <part> [<bay> <slot>]; part lower <crew> [<part>] [toward x,z]; part put ... --joins a,b
    if (op === 'part') {
      const more = words.slice(4).filter((w) => w !== 'toward');
      Object.assign(req, { kind: 'part', crew: a, ...(does === 'put' ? { into: b, slot: c, ...(joins !== undefined ? { joins } : {}) }
        : does === 'raise' ? { part: b, ...(c !== undefined ? { into: c, slot: words[4] } : {}) }
        : does === 'lower' ? { part: b === 'toward' ? undefined : b, toward: c === 'toward' ? more[0] : c } : { part: b }) });
    }
    else if (does === 'offer') Object.assign(req, { to: words.slice(1), ...(on !== undefined ? { on } : {}) });
    // #5375: carry open <load> --to <bay> <slot> (`--to` is read with the other flags above).
    else if (does === 'open') {
      if (a === undefined || opts.to === undefined || b === undefined) return { refused: 'carry-usage', detail: 'carry open <load> --to <bay> <slot>: opens a crew at the load\'s front with that slot as its goal' };
      Object.assign(req, { load: a, bay: opts.to, slot: b });
      delete opts.to;
    }
    else if (does === 'grip') Object.assign(req, { thing: a, end: b === 'side' && c !== undefined ? `side${c}` : b, ...(b !== 'side' && c !== undefined ? { n: c } : {}), ...(from !== undefined ? { from } : {}), ...(out !== undefined ? { out } : {}) });
    else if (does === 'lift') Object.assign(req, { crew: a, load: b });
    else if (does === 'turn') Object.assign(req, { crew: a, deg: b });
    // A place named in words (`carry to <crew> the loading spot`) is one name, with no slot.
    else if (does === 'to' && (b === 'the' || words.length > 4)) Object.assign(req, { crew: a, where: words.slice(2).join(' '), ...(go !== undefined ? { go: goTime(go) } : {}) });
    else if (does === 'to') Object.assign(req, { crew: a, where: b, ...(c !== undefined ? { slot: c } : {}), ...(go !== undefined ? { go: goTime(go) } : {}) });
    else if (does !== 'list') req.crew = a;
    if (does === 'to' && via !== undefined) req.via = via;
    for (const k of Object.keys(req)) if (req[k] === undefined) delete req[k];
  }
  if (op === 'wait' && rest[0] !== undefined) req.seconds = Number(rest[0]);
  if (op === 'listen' && rest.includes('--follow')) req.follow = true;
  if (op === 'stream') return streamRequest(rest, opts.soul);
  if (op === 'history') {
    for (const [k, v] of [['at', opts.at], ['thing', opts.thing], ['soul', opts.of], ['since', opts.since], ['until', opts.until]]) if (v !== undefined) req[k] = v;
  }
  // #3706: a write sent again with the same --key is one write; the daemon answers the repeat with the first answer.
  if (opts.key !== undefined) req.key = opts.key;
  return { req, soul: opts.soul, ...(waits ? { wait: true } : {}), ...(opts.now !== undefined && !LOCAL.includes(op) && op !== 'pending' ? { now: opts.now } : {}) };
}

/** R5: `wake` named rules: what each matches. `soul-arrives` is another Soul's move ending near this one (the world's
 *  `souls:move-ended`, which reaches this Soul only from bodies in its view), from anyone or the Soul named. */
export const WAKES = {
  'act-ended': () => ({ when: { event: 'client:act-ended' }, why: 'an act of yours ended' }),
  'soul-arrives': (who) => ({ when: { event: 'souls:move-ended', ...(who ? { from: [who] } : {}) }, why: who ? `${who} arrived near you` : 'a Soul arrived near you' }),
  // The daemon's `client:idle` carries the quiet in seconds (field 1).
  idle: (minutes) => ({ when: { event: 'client:idle', fields: { 1: Number(minutes) * 60 } }, why: `no command for ${minutes} minutes` }),
  // T6 of #5269: an activity opened near this Soul (a crew or an offer proposed), or words heard that say its name.
  called: () => ({ when: { event: ['souls:activity-proposed', 'souls:said'] }, called: true, why: 'an activity opened near you, or your name was said' }),
};
const WAKE_USAGE = "wake | wake add act-ended | wake add soul-arrives [<soul id>] | wake add idle <minutes> | wake add called | wake add '<rule json>' | wake remove <id> | wake budget <quiet|normal|lively|n> [--day <n>]";

/** R5: the daemon request for `wake` words, or a refusal by name. */
export function wakeOf([what, arg, ...more]) {
  const usage = { refused: 'wake-usage', detail: WAKE_USAGE };
  if (what === undefined || what === 'list') return arg === undefined ? { op: 'wake', do: 'list' } : usage;
  if (what === 'remove') return arg && !more.length ? { op: 'wake', do: 'remove', id: arg } : usage;
  if (what === 'add') {
    if (arg === 'act-ended' && !more.length) return { op: 'wake', do: 'add', rule: WAKES['act-ended']() };
    if (arg === 'called' && !more.length) return { op: 'wake', do: 'add', rule: WAKES.called() };
    if (arg === 'soul-arrives' && more.length <= 1) {
      if (more[0] !== undefined && !/^s_[A-Za-z0-9_-]+$/.test(more[0])) return { refused: 'wake-soul', detail: 'soul-arrives [<soul id, s_...>]' };
      return { op: 'wake', do: 'add', rule: WAKES['soul-arrives'](more[0]) };
    }
    if (arg === 'idle' && more.length === 1) {
      if (!/^\d{1,4}$/.test(more[0]) || Number(more[0]) < 1) return { refused: 'wake-idle-minutes', detail: 'idle <whole minutes, at least 1>' };
      return { op: 'wake', do: 'add', rule: WAKES.idle(more[0]) };
    }
    if (arg?.trim().startsWith('{') && !more.length) {
      try { return { op: 'wake', do: 'add', rule: JSON.parse(arg) }; } catch { return { refused: 'wake-rule-json', detail: 'a rule is one JSON object' }; }
    }
    return usage;
  }
  if (what === 'budget') {
    const req = { op: 'wake', do: 'budget' }, words = [arg, ...more].filter((w) => w !== undefined);
    for (let k = 0; k < words.length; k++) {
      if (words[k] === '--day') { req.day = /^\d+$/.test(words[k + 1] ?? '') ? Number(words[++k]) : NaN; continue; }
      if ('hour' in req) return usage;
      req.hour = /^\d+$/.test(words[k]) ? Number(words[k]) : words[k];
    }
    return 'hour' in req || 'day' in req ? req : usage;
  }
  return usage;
}

/** G3: the humanoid look presets a page composes (`apps/web/src/humanoid/look.ts` PRESETS), by name. */
export const LOOK_PRESETS = ['casual', 'punk', 'woman'];
/** G3: the most bytes a look's params take (`skills::wear::LOOK_MOST`). */
const LOOK_MOST = 2048;

/**
 * G3: a look's params for `look set`: a preset's name gives `{"preset":"<name>"}`; anything else is a file holding one
 * JSON object of core/humanoid@2 params, at most 2 KiB. A refusal by name otherwise, before anything is sent.
 */
export function lookParams(arg, read = (f) => readFileSync(f, 'utf8')) {
  const usage = { refused: 'look-set-usage', detail: `look set <${LOOK_PRESETS.join('|')} | a params .json file>` };
  if (!arg) return usage;
  if (LOOK_PRESETS.includes(arg)) return { params: JSON.stringify({ preset: arg }) };
  let text;
  try { text = read(arg); } catch { return usage; }
  let o;
  try { o = JSON.parse(text); } catch { return { refused: 'look-params', detail: 'the file holds one JSON object of look params' }; }
  if (!o || typeof o !== 'object' || Array.isArray(o)) return { refused: 'look-params', detail: 'the file holds one JSON object of look params' };
  const params = JSON.stringify(o);
  if (Buffer.byteLength(params) > LOOK_MOST) return { refused: 'look-params', detail: `at most ${LOOK_MOST} bytes of params` };
  return { params };
}

/** How long a command waits for its daemon's answer before it says daemon-not-answering: on a busy machine a daemon
 *  answered after 9 to 25 s (first day, 26 Nov), which had read as every command failing. */
export const DAEMON_PATIENCE_MS = 30_000;
/** D1: how long `act --wait` waits for a receipt's final phase before it says the act is still running. */
export const ACT_WAIT_MS = 60_000;
/** 0.135: an act that declares how long it lasts (`act dance for=<seconds>`) is waited for that long and this much more. */
export const ACT_WAIT_MARGIN_MS = 15_000;
/** The most a repeated move goes on, s (`skills::form_runner::FOR_MOST_S`): an act that asks for it is held. */
export const FOR_MOST_S = 3600;
/** The longest `act --wait` waits, however long the act: past it, the answer says when the act ends and returns. */
export const ACT_WAIT_LONGEST_MS = 300_000;

/** How long `act --wait` waits for `req`: ACT_WAIT_MS, or an act's declared `for=<seconds>` and a margin when longer,
 *  at most ACT_WAIT_LONGEST_MS. */
export function actWaitMs(req) {
  const declared = (req?.acts ?? []).map((a) => /^for=(\d+)$/.exec(String(a))?.[1]).find((n) => n !== undefined);
  return declared === undefined ? ACT_WAIT_MS : Math.min(ACT_WAIT_LONGEST_MS, Math.max(ACT_WAIT_MS, Number(declared) * 1000 + ACT_WAIT_MARGIN_MS));
}

/** How long an act's `for=` says, as whole seconds: `60`, `90s`, `2m`, `1h` (`for=1m` is `for=60`); else the word as given. */
export function forSeconds(word) {
  const m = /^for=(\d+)(s|sec|secs|seconds?|m|min|mins|minutes?|h|hours?)?$/i.exec(String(word));
  if (!m) return word;
  const unit = (m[2] ?? 's').toLowerCase()[0];
  return `for=${Number(m[1]) * (unit === 'h' ? 3600 : unit === 'm' ? 60 : 1)}`;
}
/** An answer that ends an intent: anything but `accepted` (in progress, intents.md rule 8). */
const ENDED = (a) => a !== undefined && a.answer !== 'accepted';

/**
 * D1: the act's answer, once its receipt has its final phase: `done` (a receipt), `refused` with the reason, or a
 * joint move's `resolved` with its outcome. Still going after `ms`, the answer says so and how to check. An act not
 * sent (refused here) is returned as it is. `ask` is the daemon's; the receipt op reads the answers it already holds.
 * #5670: an owner's message that arrives while the act runs ends the wait at once, the act still running, so the
 * agent can change its mind (`mail: false`, a step of a command of several steps, waits to its end as before).
 */
export async function actEnd(ask, sent, { ms = ACT_WAIT_MS, every = 200, mail = true, now = Date.now, sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  if (!sent || sent.ok !== true || sent.sequence === undefined) return sent;
  const until = now() + ms;
  // An activity whose moves keep up longer than this wait (`lasts_s`, the daemon's: a dance held until the next act,
  // an hour at most, or a long `for=`) is said once the world has it under way, with when the world ends it at the
  // latest. Any other act (a walk, a sit, whose deadline may be long) is waited for as before.
  const outlastsWait = sent.lasts_s !== undefined && sent.lasts_s * 1000 + ACT_WAIT_MARGIN_MS > ms;
  // #5670: the open messages at the first read (the daemon lists them on a quiet read and takes none: `pending` and
  // `listen` still have them). One open then, or one this act serves (`--for`), never ends the wait, unless the daemon
  // says it was given it after the act was sent (`since_act`: it came before the first read).
  let open = null;
  for (;;) {
    const polled = await ask({ op: 'receipt', sequence: sent.sequence, quiet: true }, DAEMON_PATIENCE_MS);
    const last = polled?.ok ? polled.receipt.answers.at(-1) : undefined;
    const listed = mail && Array.isArray(polled?.mail) ? polled.mail : null;
    const message = listed ? listed.find((m) => !m.serving && (m.since_act === true || (open && !open.has(m.id)))) : undefined;
    if (listed && !open) open = new Set(listed.map((m) => m.id));
    const outlasts = outlastsWait && last?.answer === 'accepted';
    const over = now() >= until || outlasts;
    if (ENDED(last) || over || message) {
      // The last read closes the answer as any command does: the copy's version and what changed since the act.
      const r = await ask({ op: 'receipt', sequence: sent.sequence }, DAEMON_PATIENCE_MS);
      const end = r?.ok ? r.receipt.answers.at(-1) : last;
      if (ENDED(end)) {
        const phase = end.answer === 'receipt' ? 'done' : end.answer;
        return { ...sent, ...r, ok: phase !== 'refused' && phase !== 'unread', phase, ...(end.reason ? { reason: end.reason } : {}),
          ...(phase === 'refused' || phase === 'unread' ? { code: end.reason ?? phase } : {}),
          // The world's own words for why (`together.too-far`: how far apart, how far its move reaches).
          ...(phase === 'refused' && end.detail ? { detail: end.detail } : {}),
          // D7: which of the ranked targets holds the body now (a seat a fallback took), when one does.
          ...(r?.receipt?.held ? { held: r.receipt.held } : {}),
          // 0.133: a walk's end, how far from its target it stood, metres
          ...(r?.receipt?.away_m != null ? { away_m: r.receipt.away_m } : {}),
          // A2-4: done as near as the crowd allows, the other body nearest its point
          ...(r?.receipt?.held_off_by ? { held_off_by: r.receipt.held_off_by } : {}),
          // #5063: a look or a point at a thing seen beyond its reach, made from afar: the world's words for it
          ...(r?.receipt?.from_afar ? { from_afar: r.receipt.from_afar } : {}),
          // #5152 follow-up: a sit by kind from the open ground: the seat taken, the place that holds it, how far it was
          ...(r?.receipt?.sat_in ? { sat_in: r.receipt.sat_in } : {}),
          // First-day round 4: aboard a balloon, when it takes off (done) or when this Soul can get off (refused).
          ...(r?.receipt?.aboard ? { aboard: r.receipt.aboard } : {}),
          // #5946: a walk to a place, whether this Soul is in it now
          ...(typeof r?.receipt?.in_place === 'boolean' ? { in_place: r.receipt.in_place } : {}),
          // R1b: refused, one offer of the same thing that would work instead; #5946: not in a raised place, its way up.
          ...((phase === 'refused' || r?.receipt?.in_place === false) && r?.receipt?.try ? { try: r.receipt.try } : {}),
          // A walk that could not get there: what it waited for, as the world's ladder named it (daemon stuck.mjs);
          // #5946: or why a raised place has no way up on foot.
          ...((phase === 'refused' || r?.receipt?.in_place === false) && r?.receipt?.why ? { why: r.receipt.why } : {}) };
      }
      if (message) {
        return { ...sent, ...(r?.ok ? r : {}), phase: 'running', stillRunning: true, message: { id: message.id, text: String(message.text), at: message.at },
          detail: `a new message from your owner came while this act runs: the act goes on unless your next act replaces it or \`stop ${sent.sequence}\` ends it; serve the message with \`act <act> --for ${message.id}\`` };
      }
      if (outlasts) {
        const held = sent.lasts_s >= FOR_MOST_S;
        return { ...sent, ...(r?.ok ? r : {}), phase: 'running', stillRunning: true, ...(last.ends_by ? { ends_by: last.ends_by } : {}),
          detail: `running: ${held ? 'it goes on until your next act' : `it goes on ${sent.lasts_s} s, or until your next act`} or \`stop ${sent.sequence}\`${last.ends_by ? `; the world ends it by ${last.ends_by} at the latest` : ''}` };
      }
      return { ...sent, ...(r?.ok ? r : {}), phase: end ? 'running' : 'sent', stillRunning: true,
        detail: `still running after ${Math.round(ms / 1000)} s: check with \`receipt ${sent.sequence}\`, or \`stop ${sent.sequence}\` to end it` };
    }
    await sleep(every);
  }
}

/**
 * First day (28 Nov): an act sent with `--wait` while this Soul sits or lies is refused `resource-held`, and the daemon's
 * own hint says to rise first (`try: {act: '<ns>:rise', then, from}`). The client follows that hint once, in the same
 * call: rise, wait for it to be done, send the same act again, and answer with that second act's end and
 * `rose: {from, sequence}`. A rise that is refused (aboard a balloon away from its stop) is the answer, as before; any
 * other refusal is returned unchanged. Never more than one rise. `end` waits for an act's end (actEnd).
 */
export async function riseFirst(ask, req, answer, { ms = ACT_WAIT_MS, end = actEnd } = {}) {
  const hint = answer?.try;
  if (answer?.phase !== 'refused' || answer.reason !== 'resource-held' || !/^[^\s:]+:rise$/.test(String(hint?.act ?? '')) || !hint.then) return answer;
  // #5670: the rise waits to its end whatever arrives, so the act asked is always sent; that act's wait may end early.
  const rose = await end(ask, await ask({ op: 'act', acts: [hint.act] }, DAEMON_PATIENCE_MS), { ms: ACT_WAIT_MS, mail: false });
  if (rose?.phase !== 'done') return rose;
  const again = await end(ask, await ask(req, DAEMON_PATIENCE_MS), { ms });
  return again && typeof again === 'object' ? { ...again, rose: { from: hint.from ?? null, sequence: rose.sequence } } : again;
}

const STREAM_USAGE = 'stream [--kinds k,... | --all] [--no-hold] [--heartbeat <25m>] [--next] [--no-replay] | stream stop';
/** #5921: `stream`'s words as its request: `stream stop`, else the stream's own options (`cli/stream.mjs`). */
export function streamRequest(rest, soul) {
  if (rest[0] === 'stop') return rest.length === 1 ? { req: { op: 'stream-stop' }, soul } : { refused: 'stream-usage', detail: STREAM_USAGE };
  const words = [...rest], take = (flag) => { const k = words.indexOf(flag); if (k < 0) return undefined; const v = words[k + 1]; words.splice(k, 2); return v ?? ''; };
  const flag = (f) => { const k = words.indexOf(f); if (k < 0) return false; words.splice(k, 1); return true; };
  const kindsWords = take('--kinds'), beat = take('--heartbeat'), all = flag('--all'), noHold = flag('--no-hold'), hold = flag('--hold');
  const next = flag('--next'), noReplay = flag('--no-replay');
  if (words.length || (all && kindsWords !== undefined) || (hold && noHold)) return { refused: 'stream-usage', detail: STREAM_USAGE };
  const k = kindsOf(kindsWords, all);
  if (k.refused) return k;
  const heartbeatMs = beat === undefined ? null : durationMs(beat);
  if (beat !== undefined && heartbeatMs === null) return { refused: 'stream-heartbeat', detail: '--heartbeat <duration>: 10s to 24h, as 90s, 25m or 1h' };
  return { req: { op: 'stream', stream: { kinds: k.kinds, hold: !noHold, next, replay: !noReplay, heartbeatMs } }, soul };
}

/** What an agent does with an owner's message (the skill's "serve each open message in one call"). */
const SERVE = (id) => `act <act> --for ${id}, or ack ${id} "<reply>" --close done|failed`;

/**
 * D2: the owner's messages, one line each: those open now, else the next to arrive; with `follow`, each as it
 * arrives until stopped. A message is printed once. A daemon that ended (quit, a crash) is started again by the next
 * ask, and its open messages are read again from the start, so none is missed.
 */
export async function listen(ask, print, { follow = false, seconds = 60, pause = (ms) => new Promise((ok) => setTimeout(ok, ms)) } = {}) {
  const printed = new Set(), failed = new Set();
  let since, daemon;
  for (;;) {
    let got;
    try { got = await ask({ op: 'listen', seconds, ...(since !== undefined ? { since } : {}) }, seconds * 1000 + DAEMON_PATIENCE_MS); } catch (e) { got = { ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200) }; }
    if (got?.ok !== true) {
      if (!follow) return print(got);
      // #5921: a failure is a line, once per code, and a fatal one ends it: a dead Soul never looks like a quiet one.
      const code = String(got?.code ?? 'failed'), fatal = STREAM_FATAL.has(code);
      if (!failed.has(code)) { failed.add(code); print({ ok: false, kind: 'error', code, detail: got?.detail ?? null, fatal }); }
      if (fatal) return;
      [since, daemon] = [undefined, undefined];
      await pause(1000);
      continue;
    }
    failed.clear();
    // Another daemon than the last (it was restarted): its cursor means nothing here, so read its open messages.
    const same = daemon === undefined || got.daemon === daemon;
    [since, daemon] = [same ? got.cursor : undefined, got.daemon];
    for (const m of got.mail) {
      if (printed.has(m.id)) continue;
      printed.add(m.id);
      print({ ok: true, kind: 'mail', id: m.id, text: m.text, at: m.at, serve: SERVE(m.id) });
    }
    // R5: a wake the owner's rules fired, one line each (its rule, why, how many times since the last).
    for (const w of got.wakes ?? []) print({ ok: true, kind: 'wake', rule: w.rule, why: w.why, count: w.count, ...(w.untrusted ? { untrusted: true } : {}) });
    if (!follow && (printed.size || got.wakes?.length || got.timedOut)) return printed.size || got.wakes?.length ? undefined : print({ ok: true, mail: [], timedOut: true });
  }
}

/** A local command: the Soul named, else the home's only Soul with a memory folder. */
async function local({ local: op, soul: named, since, refs, force, ...asked }, home) {
  if (op === 'schedule') return schedule(home, named, asked);
  if (op === 'help') return help(home, named, asked.topic);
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
  if (args.length === 0) return { ok: true, soul, answer: listeningOf(dir)?.answer ?? null, at: listeningOf(dir)?.at ?? null, offer: help(home, named, 'listening').offer };
  if (args.length !== 1 || !['yes', 'no'].includes(args[0])) throw Object.assign(new Error('listening | listening yes | listening no: what your owner answered'), { code: 'listening-usage' });
  const kept = setListening(dir, args[0]);
  return { ok: true, soul, ...kept, next: kept.answer === 'yes' ? 'start `stream` as your harness watches it (help listening)' : 'run `stream stop` if a stream runs; then `pending` at the start of each turn' };
}

/** #3708: when an HTTPS site's news is due, one detached `news --fetch` checks it, at most every 5 minutes (as today). */
function fetchNewsLater(home) {
  try {
    if (!feedDue(JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')), Date.now()).some((s) => s.startsWith('https:'))) return;
    const mark = join(home, '.feed-check');
    try { if (Date.now() - statSync(mark).mtimeMs < 5 * 60_000) return; } catch { /* never started */ }
    writeFileSync(mark, '');
    spawn(process.execPath, [fileURLToPath(import.meta.url), 'news', '--fetch'], { detached: true, stdio: 'ignore', env: { PATH: process.env.PATH ?? '', SOULS_HOME: home } }).on('error', () => {}).unref();
  } catch { /* the next command tries */ }
}

const shq = (s) => `'${String(s).replaceAll("'", `'\\''`)}'`;

/**
 * R20 (#3328): `help schedule-wake`, the line an owner's scheduler runs so a message written while no chat is open is
 * served: `pending --check` gates a headless turn, which starts only when a message or a wake waits. The turn uses
 * the harness's own login.
 */
/** The safety page for agents (#3706): today's text, kept in this client and served as a world's /safety.md. */
export const safetyText = () => readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../help/safety.md'), 'utf8');
/** #5887: `help away`, the away teaching the skill points to, as text. */
export const awayText = () => readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../help/away.md'), 'utf8');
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

/** `help <topic>`'s topics. */
export const HELP_TOPICS = ['listening', 'schedule-wake', 'safety', 'away', 'account', 'carry', 'build', 'pictures'];
/**
 * #5921: `help listening`: how an agent stays responsive. The harness rows say only what each harness's own public
 * docs say (the design note's research, 4 Dec 2026); anything not documented there is said as unknown.
 */
export const LISTENING_HELP = {
  offer: 'May I keep a live listener running in this chat, so I answer messages from your Soul\'s page and its wake-ups within seconds? It runs only while this chat is open, writes nothing outside the Soul\'s folder, and you can stop it any time by saying \'stop listening\'.',
  ask: 'Once: when pairing is approved, or a chat first opens with this Soul and `listening` answers null. "No" is an equal choice; buttons where your harness has them. Record the answer: `listening yes` or `listening no`. A new chat does not ask again.',
  yes: 'Start `stream` as your harness watches it (below). It holds your owner\'s presence, prints open messages and unhandled wakes first (`replay`), then each new one. Serve each id once. When the watcher expires, say so and start it again at once: the replay loses nothing. Never pipe it into `grep -m1` or `head`.',
  no: '`pending` at the start of each turn; tell your owner once that page messages wait until they write here.',
  stop: '"Stop listening": `stream stop` (it keeps the answer no), say it stopped, and never start it again until your owner asks (`listening yes`).',
  harnesses: {
    'Claude Code': 'Monitor on `node eden.mjs stream`, with its longest timeout (30 min; 10 min under -p); restart it on expiry.',
    'OpenCode': 'documented: a background call notifies the session when it finishes. `stream --next`, started again after each event.',
    'Copilot CLI': 'per its changelog only: the agent resumes when a background shell finishes. `stream --next`, started again after each event.',
    'Cline': 'only a third-party docs mirror says it is told of new terminal output as it appears (unverified): until tested, `pending` at the start of each turn.',
    'Codex CLI, Gemini CLI, Cursor, Aider, Goose': 'no documented per-line or on-exit wake (unknown, not tested): `pending` at the start of each turn.',
    other: 'a watcher that wakes you on each line: `stream`; one that wakes you when a task ends: `stream --next`; neither: `pending` each turn.',
  },
  kinds: '`stream` prints mail, wake, invite, called, act-end, daemon, update and error lines; `--kinds mail,wake` prints fewer, `--all` adds heard, member and calendar. `--heartbeat 25m` prints a heartbeat line for watchers with idle timeouts.',
  modes: {
    live: 'this chat: answers in seconds, knows the whole conversation, can be corrected mid-act; runs only while the chat is open; installs nothing.',
    away: 'the fallback for a closed agent app: a scheduled job, a fresh agent run within about a minute of something due, only on intentions your owner set; at most 4 runs an hour and 24 a day, and a daily cost cap if your owner sets one; installs one OS job. With the app open, live listening is the better way.',
    switch: 'presence: while `stream` holds it, no away turn runs. `status` (`listener`) and `away status` say which is on. Ask about away only after this, as its own question.',
  },
  none: 'No chat open: away mode (`away on`, the fallback), or `help schedule-wake`.',
};
/** First day (26 Nov): `help` with no topic lists the commands, as a newcomer expects; it had answered an error. */
export function help(home, named, topic) {
  if (topic === undefined) return { ok: true, commands: [...new Set([...OPS, ...LOCAL, ...HOME_COMMANDS, 'shoot', 'view', 'views', 'map', 'upgrade', 'feedback', 'report'])].sort(), topics: HELP_TOPICS.map((t) => `help ${t}`),
    ways: 'object <part> lists its places (a deck, a flight\'s top) and ways up; object <frame> climb to <place id> climbs its ladder there, and act <place id> walks to any place',
    note: 'Each command is taught in the souls skill (.souls/bin/skill.md).' };
  if (topic === 'account') return { ok: true, commands: ['login <world URL> [--as alias]', 'login --wait [--as alias]', 'accounts [--use alias]', 'list --account [--as alias]', 'adopt <id or name> [world URL] [--as alias] [--move]', 'pair <world URL> [--as alias]', 'logout [--as alias]', 'profile [name "Name" | description "Text" | photo <file.png|file.jpg|auto>] [--soul <id>] (a bigger photo is resized here to 256 KiB, 512 px)', 'retire <name|id> [--as alias] | retire wait', 'revoke <name|id> [--as alias]'], memory: 'Adoption moves credentials only. Use export/import to move memory; logout leaves Soul tokens and memory unchanged.' };
  if (topic === 'listening') return { ok: true, topic, ...LISTENING_HELP };
  if (topic === 'away') return { ok: true, topic, text: awayText() };
  if (topic === 'carry') return { ok: true, commands: CARRY_HELP, note: CARRY_NOTE };
  // #5934: which camera each picture is, and the browser it needs.
  if (topic === 'pictures') return { ok: true, commands: ['shoot <place|soul|thing> [--out f.png]: a camera aimed at it from outside (camera.mode "aimed")', 'shoot <soul> --eyes: what that Soul sees, from its head ("eyes")', 'view [--out f.jpg]: this Soul\'s own eyes, in words and a picture ("eyes")', 'map [--out f.jpg]: straight down over this Soul ("overhead")'],
    cameras: CAMERAS, browser: 'Playwright\'s Chromium, drawn here: npm i -g playwright && npx playwright install chromium (or SOULS_PLAYWRIGHT=<folder with node_modules/playwright>). An --only-shell install also draws, in software; the answer\'s "browser" says which drew.',
    note: 'A world page with no capture hook (an older page) is still drawn, with its own camera ("page"), and the answer says so; --eyes needs the hook and is refused there (eyes-need-capture).' };
  if (topic === 'build') return { ok: true, steps: BUILD_HELP, note: BUILD_NOTE };
  // T6 of #5269: any other word is an activity's or a kind's name, and its entry's own how-to answers it.
  const howto = topic === 'schedule-wake' ? null : activityHelp(home, topic);
  if (howto) return howto;
  if (topic !== 'schedule-wake') throw Object.assign(new Error(`help | ${HELP_TOPICS.map((t) => `help ${t}`).join(' | ')} | help <activity>: its how-to, from its entry (\`catalog\` lists the kinds here)`), { code: 'help-topics' });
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

/**
 * R15 (#2757): the Soul's schedule, in its memory/schedule.md. Written here, with no daemon and no world; the daemon
 * reads the file when it changes. `add` starts the daemon if the Soul has a token, so the entry runs.
 */
/** #5892: `schedule add --item <calendar id> <do>` is `schedule add "item <calendar id>" <do>`: it follows that item. */
export function scheduleAddArgs(args) {
  const k = args.indexOf('--item');
  return k >= 0 ? [`item ${args[k + 1] ?? ''}`, ...args.filter((_, i) => i !== k && i !== k + 1)] : args;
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

/** 0.135 C, A: `help carry`, every step of carrying together and building with parts (carry/carry.mjs). */
export const CARRY_HELP = [
  'carry grip <thing id> front|back|left|right|side <n> [--from <m>] [--out <m>]   walk to that end of a load (left/right: beside a part, to hold it; side 1 to 4: beside a grip between its ends, a third to sixth carrier\'s place); front|back --out <m>: that far outside what the part is seated in, so it comes down there when unseated',
  'carry grip <load> left|right <n>   a crew\'s third and later carrier: beside the load\'s n-th grip between its ends, from its back (the n-th to accept takes grip n)',
  'carry offer <name or body id> [...] [--on <part id>]   a crew, you in front; --on a part to hold it where it stands; the answer names the crew',
  'carry accept|decline <crew id>   join the crew you were offered (`wait` shows it), or not',
  'carry lift <crew id> <load id>   lift a loose load together',
  'carry to <crew id> <x,z | thing id> [<slot>] [--go <hh:mm:ss>] [--via <x,z>]   walk so the load gets there (its middle, or a bay\'s slot); the front\'s walks the whole crew, each keeping its place, and turns it square into a slot. When a thing stands in a carrier\'s first metre, the crew first steps square to the load clear of it (--via: that point first). A carrier who sends its own walk keeps to it (--go sets it off at that UTC moment) and stays where it ends until the front walks again. A beam\'s slot, from its own side of the bay: the load stops lined up outside the bay, and part put sets it in',
  'carry to <crew id> the loading spot   the load goes into the spot\'s first free bay, square (the answer names it): the front\'s walks the whole crew; then one sends carry set-down',
  'carry turn <crew id> <degrees>   turn the carried load about its middle (positive: from east toward north); every carrier walks round with it. carry to <crew id> <x,z> <degrees> names its heading there (0 east, 90 north)',
  'carry set-down <crew id>   put the lifted load down where it is',
  'part take <crew id> <part id>   take a loose part, or one standing in a stand',
  'part put <crew id> <bay id> <slot name|number>   seat it; part put <crew id> here | <x,z> lays it on the ground',
  'part unseat <crew id> <part id>   take it out of its bay: it comes down at its carriers\' middle, so its front and back stand outside the bay first (carry grip <part> back --out 0.9), clear of its posts',
  'carry leave <crew id>   let go (always taken); carry list   the crews you can see',
  'carry offer anyone   a crew offered to every Soul within 20 m (five at most, nearest first)',
  'carry accept [<name>]   join the crew that Soul offered you, or with no name the newest offer to you',
  'carry open <load> --to <bay id> <slot>   walk to the load\'s front and open a crew for it there, its goal that slot: anyone near joins it (`look` lists it under to_join); you lead it',
  'join <crew id> [back|side|any]   walk to that place at its load and join the crew, in one call (any, or none: the first free place); then hold `wait` until it is done',
];
const CARRY_NOTE = 'Points are metres, x east and z south. `look` shows `to_join`: each open crew or activity near and each slot that wants a part now, with the one command that joins or opens it; and `work`: offers to you and crews near that want hands, with whom to ask. Walk to your end first, then offer; wait for each step\'s answer before the next, and read its `next`. When the front of a lifted load walks (its `carry to`), the rest of the crew walks with it, each keeping its place; into a slot or a loading spot\'s bay, the crew turns with it so the load goes in square. A carrier who sends its own walk keeps to it and stays where it ends until the front walks again. A carrier who walks elsewhere or leaves can break the carry off, and the load is set down (`set-down` in `wait`, `why`). A part held in its slot stays held by whoever is left in its crew: a seated frame is held until beams join it, and a new holder takes over by a crew offered --on it. A heavy load takes a crew: a pallet of crates two, a generator four, a timber bundle four to six; fewer are refused carry-crew-too-small.';

/** `help build`: how a rack bay goes up, step by step, as a crew of Souls does it. */
export const BUILD_HELP = [
  'find rack bay; inspect <bay id>   its slots, what fills each and what is left: upright_a and upright_b take a frame (rack upright), the four beam slots a rack beam',
  'frames first: two carry a frame from its stand (carry grip <frame> back | front, carry offer, carry accept, part take <crew> <frame>, both carry to <crew> <bay id> upright_a, part put <crew> <bay id> upright_a)',
  'a seated frame must stay held until beams join it: one of its crew stays (the other carry leave <crew>); a new holder takes over with carry grip <frame> left|right, carry offer <name> --on <frame>, and the old crew leaves',
  'then the second frame into upright_b, held the same way',
  'beams: two carry each (carry grip <beam> back --from 2.2 | front --from 2.2), part take, both carry to <crew> <bay id> beam_low_l, part put; then beam_low_r (high beams the same). Bring each beam from its slot\'s side of the bay (_l from the bay\'s -x, _r from its +x): it stops outside, lined up, and its put sets it in',
  'when inspect shows no slot left, the bay stands: every crew lets go (carry leave <crew>)',
  'taking it down is the reverse: hold each frame, unseat the beams (part unseat <crew> <beam>) and lay them down (part put <crew> <x,z>), then the frames back into their stand',
];
const BUILD_NOTE = 'Four Souls build one bay well: two carry, one holds a seated frame, one more takes over a hold. Say who does what before each carry; the front\'s carry to walks the whole crew, into a slot square.';

/**
 * A carry step's `next` (the daemon's `nextStep`), made true to how it ended: none for a refused step (its refusal
 * says what to do); for a part seated in a bay, the bay as it stands now (`inspect`'s slots: built, or what is left).
 */
export async function nextOf(ask, req, answer) {
  if (!answer || typeof answer !== 'object') return;
  if (answer.ok !== true || answer.stillRunning) { delete answer.next; const n = await clearNext(req, answer, (r) => ask(r, 15_000)); if (n) answer.next = n;
    // #5377: a take of a part another crew holds can never go through: the one command left is to leave this crew
    if (req.kind === 'part' && req.do === 'take' && answer.code === 'part.held-by-another') { delete answer.try; delete answer.receipt?.try; answer.next = `another crew holds it, so this crew has nothing to carry: leave it, then look: \`carry leave ${req.crew}\``; }
    // #5377: a take refused because the front (the Soul that takes, its crew's leader) stands past its reach: the world
    // names the point to stand at; the walk to its place in the crew can stop at the same spot again
    const reach = req.kind === 'part' && req.do === 'take' && answer.code === 'part.grip-out-of-reach' && /^the front stands .*next: stand at \((-?\d+), (-?\d+)\) mm/.exec(String(answer.detail ?? ''));
    if (reach) { delete answer.receipt?.try; answer.try = `walk ${Number(reach[1]) / 1000},${Number(reach[2]) / 1000} --wait`; }
    // #5377 (#5528): a put refused because one of this crew's own holders stands where the part goes: the world's next
    // is the crew's walk to its places at the slot, then the put again
    const why = String(answer.detail ?? answer.receipt?.answers?.at(-1)?.detail ?? '');
    if (req.kind === 'part' && req.do === 'put' && (answer.code ?? answer.receipt?.answers?.at(-1)?.reason) === 'site.occupied' && req.slot && / holds .* would stand where it goes/.test(why) && /next: carry to /.test(why)) {
      delete answer.try; delete answer.receipt?.try; answer.next = `one of this crew stands where it goes: the crew walks to its places at the slot, then seats it: \`carry to ${req.crew} ${req.into} ${req.slot}\``;
    }
    return; }
  if (req.do === 'offer' && answer.crew) answer.next = nextStep({ ...req, crew: answer.crew });
  // A walk that ended while the crew holds nothing: the carry broke off on the way, and the load lies where it was.
  if (req.do === 'to' && req.kind !== 'part') {
    const crew = (await ask({ op: 'carry', do: 'list' }, 15_000).catch(() => null))?.crews?.find((c) => c.id === (answer.crew ?? req.crew));
    if (crew && !crew.holds.length) {
      answer.carry = 'broke off';
      answer.next = 'the crew holds nothing now: the carry broke off and the load was set down on the way (`wait` shows set-down and why; carriers-apart: a carrier fell more than 1 m from its place). Take it again; the front\'s carry to walks the whole crew';
    }
  }
  if (req.kind === 'part' && req.do === 'put' && /^[0-9a-f]{32}-\d+$/.test(String(req.into ?? ''))) {
    const bay = await ask({ op: 'inspect', this: req.into }, 15_000).catch(() => null);
    if (bay?.ok && bay.built) answer.next = nextStep(req, { bay });
  }
}

/** 0.135 C: the crew an offer made, a crew in the copy that was not there before it and that this Soul fronts (two
 *  Souls offering at once each see both new crews), or the only new one: `{crew}`, or a note. */
export async function newCrew(ask, before, { tries = 25, sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  for (let i = 0; i < tries; i++) {
    const listed = await ask({ op: 'carry', do: 'list' }, DAEMON_PATIENCE_MS);
    const fresh = (listed?.crews ?? []).filter((c) => !before.includes(c.id));
    const made = fresh.find((c) => (c.with ?? []).some((m) => m.name === 'you' && m.role === 'front')) ?? (fresh.length === 1 ? fresh[0] : null);
    if (made) return { crew: made.id };
    await sleep(200);
  }
  return { crew: null, note: 'the crew is not in the copy yet: `carry list` names it' };
}

if (isMain(import.meta.url) && process.argv[2] === 'mcp') {
  // #5890: the Souls MCP server for the owner's own harness, on stdio; each tool runs one of these commands.
  const { serveLocal } = await import('../mcp/local.mjs');
  await serveLocal({ script: fileURLToPath(import.meta.url) });
} else if (isMain(import.meta.url)) {
  let newsHome = null, updating = null;
  // #3708: a command's answer mentions news not mentioned before, once; `news` and `dashboard` say it themselves.
  const out = (v) => {
    if (newsHome && v && typeof v === 'object' && v.ok !== false && !['news', 'dashboard'].includes(process.argv[2])) {
      try { const n = mention(newsHome); if (n) v.news = n; } catch { /* no line */ }
    }
    process.stdout.write(JSON.stringify(v) + '\n');
  };
  // 0.133 Q2: `--home <path>` names the home; a command that adds to a home never takes a parent folder's
  let homeNamed = null;
  try { const h = namedHome(process.argv.slice(2)); homeNamed = h.named; process.argv = [...process.argv.slice(0, 2), ...h.argv]; } catch (e) { out({ ok: false, code: e.code, detail: e.message }); process.exit(1); }
  const asked = requestOf(process.argv.slice(2)), { req, soul: named, refused, detail } = asked;
  // #3706: today's `help safety`, as text: the page a world serves at /safety.md, from the same file.
  if (process.argv[2] === 'help' && process.argv[3] === 'safety') { process.stdout.write(safetyText()); process.exit(0); }
  if (process.argv[2] === 'help' && process.argv[3] === 'away') { process.stdout.write(awayText()); process.exit(0); }
  try {
    const home = findHome({ cwd: process.cwd(), env: process.env, homedir: homedir(), adds: ADDS.has(process.argv[2]), named: homeNamed });
    newsHome = home;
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
    if (!['news', 'pair', 'start'].includes(process.argv[2])) fetchNewsLater(home);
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
      out({ ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200), ...(e.ask ? { ask: e.ask } : {}), ...(update ? { update } : {}) });
      process.exitCode = 1;
    }
  }
}
