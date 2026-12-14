#!/usr/bin/env node
// What a seat's walk cost its agent, and how often the world said no (#8121): the one reader over a seat's command log.
// `errands.mjs score` and the first-day walk both print its table and keep it in their JSON. It runs nothing.
//
//   node tools/client-eval/walk-counts.mjs <recording.jsonl> [--json]
//     a first-day walk's agent/transcript.jsonl, or a trimmed recording such as results/*.recording.jsonl: the agent's
//     events, one a line, each with its errand as `step`
//
// The words, each used the same way in the table and the JSON:
//
// - Errand: one thing the person asked. One battery item; one step of the first-day walk.
// - Step: one message of the model. Events that share a message id are one step.
// - Intent: one command that asks the world for something (live.mjs `isIntent`): an act, words, a join, a calendar
//   write, a plan. `ack` answers the owner, `now` captions and `stop` ends what is under way: none is counted.
// - Refused: the answer is a refusal, whoever gave it. The client's own (`act-word-ambiguous`, never sent) and the
//   world's (`not-permitted`) both cost the agent a step, so both count, by the code the agent was shown.
// - Accepted: the world took it, whether or not it then ended well. An act taken and cut short later is accepted, and
//   is listed apart by what ended it. Whether it was the RIGHT act is not read here: `sit:fire circle` that went to
//   another fire circle (9 Dec) is accepted. "Done as asked" is the errand's own check.
// - Unanswered: the log holds no answer either way: words sent without a wait (`ok: true` says only "sent"), a plan
//   (its steps' answers go to the listener), an answer the agent cut (`| head -c 400`). It is in no rate. A later
//   `receipt <n>` in the same errand settles it.
//
// - Wish and retry. A wish is one thing the agent tried to get; its FIRST TRY is its first intent. A later intent in the
//   same errand is a RETRY of the same wish when either holds:
//     1. the intent of its sort just before it (moves; words; the calendar) was refused. 9 Dec, hungry: `act eat`
//        refused, `act eat:<bowl>` refused, `act take:<bowl>` accepted: one wish, three tries. Music: `music:bandstand`
//        refused, `play_happy:<stand>` accepted: one wish, though not one word of the act is the same;
//     2. it repeats an act refused earlier in the errand, even after something else was accepted. Hungry again: after the
//        take, `eat:<bowl>` is sent and refused once more: still the eating wish, not a new one. Quiet-read:
//        `walk:<chair> sit:<chair>` refused, `walk:<chair>` accepted, `sit:<chair>` accepted: one wish.
//   Otherwise it is a new wish. The log cannot tell an agent that gave up and moved on from one that tried another way;
//   rule 1 counts both as a retry. So a new wish straight after a refusal is not counted as a wish: its refusal, if
//   any, is still in the table. A wish is never carried over to the next errand.
// - Accepted on the first try: wishes whose first try was accepted, of the wishes whose first try has an answer.
//   A wish the world rightly cannot grant (a cinema Eden has not got) counts against it like any other.
import { isMain } from '../lib/is-main.mjs';
import { readJsonl } from '../playtest/lib/jsonl.mjs';
import { isIntent, outcomeOf } from '../playtest/arena/new-engine/live.mjs';

const textOf = (c) => (typeof c === 'string' ? c : Array.isArray(c) ? c.map((x) => (typeof x === 'string' ? x : x?.text ?? '')).join('') : '');
const jsonLines = (s) => String(s).split('\n').flatMap((l) => { try { const d = JSON.parse(l); return d && typeof d === 'object' && !Array.isArray(d) ? [d] : []; } catch { return []; } });

/** A shell line's commands, each as its words: split at `;`, `&`, `|` and new lines outside quotes (the `&` of `2>&1`
 *  is none); quotes and backslashes taken off; a `sh -c '<line>'` around it (Codex's) opened. */
export function shellCommands(line) {
  const cmds = [[]]; let cur = '', any = false, q = null;
  const word = () => { if (any) cmds.at(-1).push(cur); cur = ''; any = false; };
  const s = String(line ?? '');
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if (ch === '\\' && q !== "'") {
      const next = s[++i] ?? '';
      if (next === '\n') continue;
      cur += q && !'"\\$`'.includes(next) ? ch + next : next; any = true;
    } else if (q) { if (ch === q) q = null; else cur += ch; }
    else if (ch === '"' || ch === "'") { q = ch; any = true; }
    else if (';&|\n'.includes(ch) && !(ch === '&' && cur.endsWith('>'))) { word(); if (cmds.at(-1).length) cmds.push([]); }
    else if (/\s/.test(ch)) word();
    else { cur += ch; any = true; }
  }
  word();
  return cmds.filter((c) => c.length).flatMap((c) => (/^(?:\S*\/)?(?:ba|z|da)?sh$/.test(c[0]) && /^-\w*c$/.test(c[1] ?? '') && c[2] !== undefined ? shellCommands(c[2]) : [c]));
}

/** The Soul client's commands in a shell line, each as its words, less redirections and the Soul named before the command
 *  (`--soul <id>`, or a name: the client's own words are all lower case). */
export function clientCommands(line) {
  return shellCommands(line).flatMap((c) => {
    if (c[0] !== 'node' || !/^(?:\S*\/)?(?:soul|eden)\.mjs$/.test(c[1] ?? '')) return [];
    let words = c.slice(2).filter((w) => !/^\d?>/.test(w));
    if (words[0] === '--soul') words = words.slice(2);
    if (/^(?:[A-Z]|s_)/.test(words[0] ?? '') && words.length > 1) words = words.slice(1);
    return [words];
  });
}

/** One errand's log from its agent's events: {steps, tools, commands: [{step, words, answer, ran}]}. `ran` is false when
 *  the agent's app or the shell stopped the command before the client answered. `log`: the client's own log of the same
 *  commands ({words, answer}), when the seat kept one: its answers are whole where the agent cut them. */
export function logOf(events, log = null) {
  const ids = new Set(), commands = [], open = new Map(); let tools = 0;
  for (const [i, e] of events.entries()) {
    if (e.type === 'assistant') ids.add(e.message?.id ?? `event-${i}`);
    for (const c of Array.isArray(e.message?.content) ? e.message.content : []) {
      if (e.type === 'assistant' && c.type === 'tool_use') {
        tools++;
        const mine = c.name === 'Bash' ? clientCommands(c.input?.command).map((words) => ({ step: ids.size, words, answer: null, ran: true })) : [];
        commands.push(...mine);
        open.set(c.id, mine);   // an app may use an id again in a later turn: a result answers the newest call with its id
      } else if (e.type === 'user' && c.type === 'tool_result' && open.has(c.tool_use_id)) {
        const mine = open.get(c.tool_use_id), text = textOf(c.content), answers = jsonLines(text);
        open.delete(c.tool_use_id);
        if (mine.length === 1) mine[0].answer = answers.at(-1) ?? null;
        else if (answers.length === mine.length) mine.forEach((m, k) => { m.answer = answers[k]; });
        if (c.is_error && !answers.length && !/timed? ?out/i.test(text)) for (const m of mine) m.ran = false;
      }
    }
  }
  if (log) {
    let from = 0;
    for (const row of log) {
      const k = commands.findIndex((c, j) => j >= from && JSON.stringify(c.words) === JSON.stringify(row.words));
      if (k >= 0) { Object.assign(commands[k], { answer: row.answer ?? null, ran: true }); from = k + 1; }
    }
  }
  return { steps: ids.size, tools, commands };
}
/** The same from a scripted seat's command log alone: it has no model, so no steps and no tool calls. */
export const logOfCommands = (rows) => ({ steps: null, tools: null, commands: rows.filter((c) => c.words?.[0] !== 'pending').map((c) => ({ step: null, words: c.words ?? [], answer: c.answer ?? null, ran: true })) });

/** How one intent was answered: {end: 'accepted' | 'refused' | 'unanswered', code, short}. `short`: what cut an accepted
 *  one off. */
export function endOf(answer) {
  if (!answer) return { end: 'unanswered', code: null, short: null };
  const said = answer.receipt?.answers ?? [], took = said.some((a) => ['accepted', 'receipt', 'resolved'].includes(a.answer));
  const o = outcomeOf(answer);
  if (took || ['done', 'running'].includes(answer.phase) || (answer.ok === true && [answer.joined, answer.left, answer.opened].some(Boolean))) return { end: 'accepted', code: null, short: o.end === 'refused' ? o.cause : null };
  if (o.end === 'refused') return { end: 'refused', code: o.cause, short: null };
  return { end: 'unanswered', code: null, short: null };
}

const SAYS = new Set(['say', 'shout', 'whisper', 'converse', 'pray']);
const sortOf = (w0) => (SAYS.has(w0) ? 'words' : w0 === 'calendar' ? 'calendar' : 'moves');
/** What an intent asks for: an act line's acts (its flags and their values, and `for=60` parts, left out), else the
 *  command and, unless it is words, what it names. */
export function asksOf(words) {
  const [w0, ...rest] = words, plain = [];
  for (let i = 0; i < rest.length; i++) { if (['--for', '--now', '--key', '--soul'].includes(rest[i])) i++; else if (!rest[i].startsWith('--')) plain.push(rest[i]); }
  if (w0 === 'act') return plain.filter((w) => !/^\w+=/.test(w));
  return [SAYS.has(w0) ? w0 : [w0, ...plain.slice(0, w0 === 'calendar' ? 1 : 2)].join(' ')];
}
const counted = (words) => isIntent(words) && !['ack', 'now', 'stop'].includes(words[0]);

/** One errand's counts from its log. */
export function countErrand({ id, asked = true, simple = false }, log) {
  const ran = log.commands.filter((c) => c.ran), receipts = new Map();
  for (const c of ran) if (c.answer?.receipt?.sequence != null) receipts.set(c.answer.receipt.sequence, c.answer.receipt);
  const tries = [], refusedActs = new Set(), lastEnd = {}, otherRefused = [];
  for (const c of ran) {
    if (!counted(c.words)) {
      const o = c.answer ? outcomeOf(c.answer) : null;
      if (o?.end === 'refused') otherRefused.push({ command: c.words[0] ?? '', code: o.cause });
      continue;
    }
    let e = endOf(c.answer);
    const later = receipts.get(c.answer?.sequence);
    if (later && e.end !== 'refused' && later.answers?.length) {
      const last = later.answers.at(-1), bad = last.answer === 'refused' || last.answer === 'unread';
      e = endOf({ ok: !bad, phase: bad ? 'refused' : undefined, code: last.reason ?? last.answer, receipt: later });
    }
    const asks = asksOf(c.words), sort = sortOf(c.words[0]);
    const retry = lastEnd[sort] === 'refused' || (sort === 'moves' && asks.some((a) => refusedActs.has(a)));
    if (e.end === 'refused') for (const a of asks) refusedActs.add(a);
    lastEnd[sort] = e.end;
    tries.push({ step: c.step, asks, ...e, retry, try: e.end === 'refused' && !!c.answer?.try, stop: e.end === 'refused' && c.answer?.stop === true });
  }
  const before = (t) => (t?.step == null ? null : t.step - 1);
  return { id, asked, simple, steps: log.steps, commands: ran.length, toolCalls: log.tools, notRun: log.commands.length - ran.length,
    stepsBeforeFirstIntent: before(tries[0]), stepsBeforeFirstAccepted: before(tries.find((t) => t.end === 'accepted')), tries, otherRefused };
}

const median = (xs) => { const s = xs.filter(Number.isFinite).sort((a, b) => a - b), m = s.length >> 1; return s.length ? (s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2) : null; };
const share = (n, of) => (of ? Math.round((n / of) * 1000) / 1000 : null);
const tallyBy = (xs, key) => { const m = new Map(); for (const x of xs) m.set(key(x), [...(m.get(key(x)) ?? []), x]); return [...m].sort((a, b) => b[1].length - a[1].length); };

/** A walk's counts from its errands' (`countErrand`). The medians are over the errands a person asked; the intents are
 *  every one the agent sent. */
export function countWalk(errands) {
  const tries = errands.flatMap((e) => e.tries), n = (end) => tries.filter((t) => t.end === end).length;
  const firsts = tries.filter((t) => !t.retry), known = firsts.filter((t) => t.end !== 'unanswered'), took = known.filter((t) => t.end === 'accepted').length;
  const asked = errands.filter((e) => e.asked), simple = asked.filter((e) => e.simple);
  const over = (es, k) => { const xs = es.map((e) => e[k]).filter(Number.isFinite); return { median: median(xs), errands: xs.length }; };
  return {
    intents: tries.length, accepted: n('accepted'), refused: n('refused'), unanswered: n('unanswered'), refusedShare: share(n('refused'), n('accepted') + n('refused')),
    wishes: firsts.length, firstTry: { accepted: took, of: known.length, share: share(took, known.length) },
    askedErrands: asked.length, stepsBeforeFirstIntent: over(asked, 'stepsBeforeFirstIntent'), stepsBeforeFirstAccepted: over(asked, 'stepsBeforeFirstAccepted'),
    commands: over(asked, 'commands'), toolCalls: over(asked, 'toolCalls'), simple: { commands: over(simple, 'commands'), toolCalls: over(simple, 'toolCalls') },
    refusals: tallyBy(tries.filter((t) => t.end === 'refused'), (t) => t.code).map(([code, ts]) => ({ code, n: ts.length, withTry: ts.filter((t) => t.try).length, stop: ts.filter((t) => t.stop).length, asked: [...new Set(ts.map((t) => t.asks.join(' ')))] })),
    cutShort: tallyBy(tries.filter((t) => t.short), (t) => t.short).map(([code, ts]) => ({ code, n: ts.length })),
    otherRefused: tallyBy(errands.flatMap((e) => e.otherRefused), (r) => `${r.command}: ${r.code}`).map(([what, rs]) => ({ what, n: rs.length })),
    notRun: errands.reduce((s, e) => s + e.notRun, 0), errands,
  };
}

const pct = (x) => (x == null ? '–' : `${Math.round(x * 1000) / 10} %`), val = (m) => m.median ?? '–';
const cell = (s) => String(s).replace(/\b[0-9a-f]{32}(?=-\d)/g, '…').replace(/\|/g, '/').replace(/\s+/g, ' ');   // a world's id is cut from its things' ids
/** The counts as one small table, and the refusals by code under it. */
export function walkTable(w) {
  const L = ['| intents | |', '|---|---|',
    `| sent | ${w.intents} |`, `| accepted / refused / no answer in the log | ${w.accepted} / ${w.refused} / ${w.unanswered} (refused: ${pct(w.refusedShare)}) |`,
    `| **wishes accepted on the first try** | **${w.firstTry.accepted} of ${w.firstTry.of}** (${pct(w.firstTry.share)}) |`,
    `| steps before the first intent, median | ${val(w.stepsBeforeFirstIntent)} (${w.stepsBeforeFirstIntent.errands} of ${w.askedErrands} errands) |`,
    `| steps before the first accepted intent, median | ${val(w.stepsBeforeFirstAccepted)} (${w.stepsBeforeFirstAccepted.errands} of ${w.askedErrands} errands) |`,
    `| commands per errand, median | ${val(w.commands)} to the client, ${val(w.toolCalls)} tool calls in all |`,
    `| the same, a simple errand (one sit, one walk to a named place, one say) | ${val(w.simple.commands)} to the client, ${val(w.simple.toolCalls)} tool calls in all (${w.simple.commands.errands} errands) |`,
    '', `| refused, by code | times | with a \`try\` | a stop | asked |`, '|---|---|---|---|---|'];
  for (const r of w.refusals) L.push(`| ${cell(r.code)} | ${r.n} | ${r.withTry} | ${r.stop} | ${r.asked.slice(0, 8).map((a) => `\`${cell(a).slice(0, 60)}\``).join(', ')}${r.asked.length > 8 ? ', …' : ''} |`);
  if (!w.refusals.length) L.push('| none | 0 | | | |');
  const also = [];
  if (w.cutShort.length) also.push(`accepted, then cut short: ${w.cutShort.map((c) => `${c.code} ${c.n}`).join(', ')}`);
  if (w.otherRefused.length) also.push(`other commands refused (not intents): ${w.otherRefused.map((c) => `${c.what} ${c.n}`).join(', ')}`);
  if (w.notRun) also.push(`client commands the agent's app or shell stopped before they ran (not intents): ${w.notRun}`);
  if (also.length) L.push('', `Also: ${also.map(cell).join('; ')}.`);
  return L.join('\n');
}

/** A recording's counts: events in order, each with its errand as `step` (and `path`, the first-day walk's). `about(step)`
 *  says what an errand is ({asked, simple}); a trimmed recording says so itself, on its `errand` lines. */
export function countRecording(events, about = () => ({})) {
  const by = new Map();
  for (const e of events) {
    if (e.step === undefined) continue;
    const g = by.get(e.step) ?? { id: e.step, ...about(e.step), events: [] };
    if (e.type === 'errand') Object.assign(g, { asked: e.asked ?? true, simple: e.simple ?? false }); else g.events.push(e);
    by.set(e.step, g);
  }
  return countWalk([...by.values()].map(({ events: es, ...g }) => countErrand(g, logOf(es))));
}

if (isMain(import.meta.url)) {
  const [file, ...flags] = process.argv.slice(2);
  if (!file) { process.stderr.write('usage: walk-counts.mjs <recording.jsonl> [--json]\n'); process.exit(2); }
  const w = countRecording(readJsonl(file));
  process.stdout.write(`${flags.includes('--json') ? JSON.stringify(w, null, 1) : walkTable(w)}\n`);
}
