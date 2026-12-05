// The thin command's words as the request it sends its daemon (part of the thin command, souls.mjs, moved here by
// #6098): the commands (OPS, LOCAL), `requestOf` and the argument forms it reads.

import { readFileSync } from 'node:fs';
import { HOME_COMMANDS } from '../home/commands.mjs';
import { goTime } from '../carry/carry.mjs';
import { kindsOf } from '../daemon/stream-lines.mjs';
import { durationMs } from './stream.mjs';
import { reflexRequest } from './reflex.mjs';

export const OPS = [
  'ack',
  'presence',
  'act',
  'batch',
  'browse',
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
  'plan',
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
/** K08: the reads that answer from the copy at once and take `--fresh` (wait for the world first, at most 2 s). */
export const FRESH_READS = ['look', 'here', 'find', 'inspect', 'query', 'catalog', 'context', 'browse', 'batch'];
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
  const own = ['whatson', 'calendar'].includes(args[0]) ? ['--hours', '--place', '--in'] : args[0] === 'find' ? ['--in', '--verb', '--state'] : args[0] === 'browse' ? ['--kind'] : [];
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
  // K08 (#6058): a read answers at once from the copy, with its age; `--fresh` waits for the world to confirm it first,
  // at most 2 s (the daemon's REFRESH_WITHIN), as every read did before.
  const fresh = args.includes('--fresh');
  if (fresh) args.splice(args.indexOf('--fresh'), 1);
  const [op = 'status', ...rest] = args;
  if (fresh && !FRESH_READS.includes(op)) return { refused: 'fresh-usage', detail: `--fresh goes on a read: ${FRESH_READS.join(', ')}` };
  if (op === 'schedule') {
    const [sub = 'list', ...more] = rest;
    return { local: op, soul: opts.soul, sub, args: more, until: opts.until, missed: opts.missed };
  }
  if (op === 'help') return { local: op, soul: opts.soul, topic: rest.length ? rest.join(' ') : undefined };
  if (op === 'memory' || op === 'remember' || op === 'listening') return { local: op, soul: opts.soul, args: rest };
  if (LOCAL.includes(op)) return { local: op, soul: opts.soul, since: opts.since ?? null, refs: rest.includes('--refs'), force: rest.includes('--force') };
  if (!OPS.includes(op)) return { refused: 'unknown-command', detail: `one of ${OPS.join(', ')}` };
  const req = { op: RENAMED[op] ?? op };
  if (fresh) req.fresh = true;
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
  if (op === 'find') { req.words = rest.join(' '); if (opts.limit) req.limit = Number(opts.limit); if (opts.in) req.in = opts.in; if (opts.verb) req.verb = opts.verb; if (opts.state) req.state = opts.state; }
  if (op === 'act' || op === 'can') req.acts = rest.map(forSeconds);
  if ((op === 'act' || op === 'object') && opts.for !== undefined) req.for = opts.for;
  if (op === 'inspect') req.this = rest[0];
  // K11: `browse [<id>]` and `catalog`, a page from --cursor.
  if (op === 'browse') {
    if (rest.includes('--all')) { req.all = true; rest.splice(rest.indexOf('--all'), 1); }
    if (rest[0] !== undefined) req.this = rest[0];
    if (opts.kind) req.kind = opts.kind;
  }
  if ((op === 'browse' || op === 'catalog') && opts.cursor !== undefined) req.cursor = Number(opts.cursor);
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
  // K28: `plan '<step>' ...` sets a plan (one quoted step each); `plan` lists it; `plan go [--skip]`; `plan stop`.
  if (op === 'plan') {
    const words = [...rest], e = words.indexOf('--ends'), skip = words.includes('--skip');
    const ends = e >= 0 ? durationMs(words.splice(e, 2)[1]) : undefined;
    if (ends === null) return { refused: 'plan-ends', detail: '--ends <n>s|m|h' };
    const [first] = words;
    if (first === undefined || first === 'list') return { req: { op: 'plan', do: 'list' }, soul: opts.soul };
    if (first === 'go' && words.length === (skip ? 2 : 1)) return { req: { op: 'plan', do: 'go', skip }, soul: opts.soul };
    if (first === 'stop' && words.length === 1) return { req: { op: 'plan', do: 'stop' }, soul: opts.soul };
    return { req: { op: 'plan', do: 'set', steps: words, ...(ends ? { endsMs: ends } : {}) }, soul: opts.soul };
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

/** How long an act's `for=` says, as whole seconds: `60`, `90s`, `2m`, `1h` (`for=1m` is `for=60`); else the word as given. */
export function forSeconds(word) {
  const m = /^for=(\d+)(s|sec|secs|seconds?|m|min|mins|minutes?|h|hours?)?$/i.exec(String(word));
  if (!m) return word;
  const unit = (m[2] ?? 's').toLowerCase()[0];
  return `for=${Number(m[1]) * (unit === 'h' ? 3600 : unit === 'm' ? 60 : 1)}`;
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

/**
 * R15 (#2757): the Soul's schedule, in its memory/schedule.md. Written here, with no daemon and no world; the daemon
 * reads the file when it changes. `add` starts the daemon if the Soul has a token, so the entry runs.
 */
/** #5892: `schedule add --item <calendar id> <do>` is `schedule add "item <calendar id>" <do>`: it follows that item. */
export function scheduleAddArgs(args) {
  const k = args.indexOf('--item');
  return k >= 0 ? [`item ${args[k + 1] ?? ''}`, ...args.filter((_, i) => i !== k && i !== k + 1)] : args;
}
