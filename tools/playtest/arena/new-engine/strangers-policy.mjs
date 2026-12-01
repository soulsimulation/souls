#!/usr/bin/env node
// The strangers' one policy (#5269 T1, plan section 3): a small generic program, no model, that every seat of the
// strangers test runs unchanged in its own process, home and served client. It knows no kind, no slot name and no
// other seat: it reads only what its own client prints and runs only commands its client printed.
//
// Each turn, after its own think time:
//   1. a command the last answer left for it: a refusal's `try`, else the answer's `next`, when either is a command
//   2. else `look`: if `to_join` has a line, run its command (a line whose command is a `join` first)
//   3. else, when its owner's one message names a goal and a wanted step is listed that names it (two of the
//      message's words in a row, `named`), open it (run that line's command)
//   4. else, a `look <id>` line that names the goal: read it, and a place it lists that can be filled now
//      (`can_fill`, the same lines) is the next turn's command, by the same rule
//   5. else `wait`, and a `next` in what the wait brought is the next turn's command
//
// What it reads, the contract with the client (T5 builds `to_join`; on main it is absent):
//   - `look`'s `to_join`: lines, each a string or {line|text, command}. A line's command is its `command`, else its
//     last `backquoted` span, else the words after its last ": ". A command starting with `join` joins an open
//     activity; a `look <id>` reads (an assembly's count line, E303); any other is a wanted step that opens one.
//   - an answer's `next`, and a refusal's `try` (`try` or `receipt.try`; a string, or {act} as `act <act>`): run only
//     when they are a command by the same rule. A line that still holds a `<placeholder>` or a choice (`a | b`) is
//     advice for an agent, not a command, and is never run.
//
//   node strangers-policy.mjs --folder <seat folder> --soul <id> [--think 2-90] [--seed <n>] [--late <s>] [--minutes <m>]
//
// The seat's folder holds its own `.souls` home (paired by the harness, as its owner would) and its transcript
// (`commands.jsonl`, seat.mjs) and `policy.jsonl` (each turn's choice and why). Nothing is shared with another seat.
import { appendFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { seatOf, seatEnv } from './seat.mjs';

/** The client's own words for a command it printed: the `command` of a line object, else the last `quoted` span, else
 *  the words after the last ": ". A placeholder (`<id>`), a choice (`a | b`) or prose is not a command → null. */
export function commandIn(line) {
  if (line == null) return null;
  if (typeof line === 'object') {
    if (typeof line.command === 'string') return commandIn(`\`${line.command}\``);
    if (typeof line.act === 'string') return commandIn(`\`act ${line.act}\``);
    return commandIn(line.line ?? line.text ?? null);
  }
  const text = String(line).trim();
  const quoted = [...text.matchAll(/`([^`]+)`/g)].map((m) => m[1].trim());
  const cmd = quoted.length ? quoted.at(-1) : text.includes(': ') ? text.slice(text.lastIndexOf(': ') + 2).trim() : null;
  if (!cmd || /[<>|]/.test(cmd) || /[.;!?]$/.test(cmd) || /^\(/.test(cmd)) return null;
  // a command is a verb and its words, as the client prints them: a lowercase verb, no sentence
  if (!/^[a-z][a-z-]*( |$)/.test(cmd) || cmd.split(/\s+/).length > 12) return null;
  return cmd;
}

/** A command line as words, quotes kept together (`say "I can help"` → ['say', 'I can help']). */
export function wordsOf(cmd) {
  const out = [];
  for (const m of String(cmd).matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)) out.push(m[1] ?? m[2] ?? m[3]);
  return out;
}

/** `look`'s `to_join` lines with their commands: [{line, command, joins}] (lines with no command are left out). */
export function toJoin(look) {
  const lines = Array.isArray(look?.to_join) ? look.to_join : [];
  return lines.map((l) => ({ line: typeof l === 'string' ? l : (l?.line ?? l?.text ?? JSON.stringify(l)), command: commandIn(l) }))
    .filter((x) => x.command).map((x) => ({ ...x, joins: /^join( |$)/.test(x.command) }));
}

const STOP = new Set(['the', 'and', 'for', 'with', 'you', 'your', 'can', 'one', 'more', 'from', 'into', 'that', 'this', 'help', 'please']);
const keyWords = (text) => new Set(String(text ?? '').toLowerCase().split(/[^a-z0-9]+/).filter((w) => w.length > 2 && !STOP.has(w)));
/** How many of the owner's words a line shares (a plural's `s` aside). */
export function shared(message, line) {
  const m = keyWords(message), stem = (w) => w.replace(/s$/, '');
  const ms = new Set([...m].map(stem));
  return [...keyWords(line)].filter((w) => ms.has(stem(w))).length;
}

/**
 * How well a line names the owner's goal (#5377): the most of the owner's words it holds in a row (`rack-bay`: 2;
 * deck-bay's "a rack upright" holds them only one at a time). A line names it when it holds two in a row, or the one
 * word of a one-word goal: "the rack bay" is not the deck bay, though both lines say rack and bay.
 */
export function named(message, line) {
  const stem = (w) => w.replace(/s$/, ''), m = new Set([...keyWords(message)].map(stem));
  let run = 0, most = 0;
  for (const w of String(line ?? '').toLowerCase().split(/[^a-z0-9]+/).filter(Boolean)) { run = m.has(stem(w)) ? run + 1 : 0; most = Math.max(most, run); }
  return most >= Math.min(2, m.size) ? most : 0;
}

/** The refusal's `try` or the answer's `next`, as a command, or null. */
export function followUp(answer) {
  if (!answer || typeof answer !== 'object') return null;
  const refused = answer.ok === false || answer.phase === 'refused';
  const tried = answer.try ?? answer.receipt?.try;
  if (refused && tried) { const c = commandIn(typeof tried === 'object' ? tried : `\`${tried}\``); if (c) return { command: c, from: 'try' }; }
  const nexts = [answer.next, ...(Array.isArray(answer.events) ? answer.events.map((e) => e?.next) : [])].filter(Boolean);
  for (const n of nexts) { const c = commandIn(typeof n === 'object' ? n : n); if (c) return { command: c, from: 'next' }; }
  return null;
}

/**
 * One turn's choice from what the client printed. `look`: the look answer; `message`: the owner's goal, or null;
 * `pending`: a command the last answer left; `refused`: commands refused before (not chosen again from a look).
 * → {command, why} or {command: 'wait', why}
 */
export function decide({ look = null, message = null, pending = null, refused = new Set() }) {
  if (pending) return { command: pending.command, why: pending.from, ...(pending.for ? { for: pending.for } : {}) };
  const lines = toJoin(look).filter((x) => !refused.has(x.command));
  const join = lines.find((x) => x.joins);
  if (join) return { command: join.command, why: 'to_join', line: join.line };
  if (message) {
    const best = lines.filter((x) => !x.joins && !/^look /.test(x.command)).map((x) => ({ ...x, run: named(message, x.line), score: shared(message, x.line) })).filter((x) => x.run > 0).sort((a, b) => b.run - a.run || b.score - a.score)[0];
    if (best) return { command: best.command, why: 'wanted step for the owner\'s goal', line: best.line };
    // #5377: `look` lists the nearest assemblies' places within its four lines; the goal's own are read from its look
    const read = lines.filter((x) => /^look /.test(x.command) && named(message, x.line) > 0)[0];
    if (read) return { command: read.command, why: 'read the owner\'s goal', line: read.line };
  }
  return { command: 'wait', why: lines.length ? 'nothing here fits the owner\'s goal' : 'look lists nothing to join' };
}

/** How many turns a refused command is left out of a look's choices. */
export const AGAIN_AFTER = 4;

/** A small seeded generator (mulberry32): each seat its own, so think times differ and runs repeat. */
export function rng(seed) {
  let a = seed >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
/** A think time in seconds within [lo, hi]. */
export const thinkOf = (random, [lo, hi]) => lo + random() * (hi - lo);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/**
 * The seat's life: join the world, read the owner's message, then turns until `untilMs`. `cli(...words)` → answer
 * (seat.mjs); `note(row)` keeps each turn. → {turns}
 */
export async function live({ cli, think = [2, 90], seed = 1, untilMs, note = () => {}, now = Date.now, nap = sleep, waitS = 30 }) {
  const random = rng(seed);
  const joined = await cli('act', 'life:join', '--wait');
  note({ at: now(), turn: 0, command: 'act life:join --wait', ok: joined.ok !== false, code: joined.code ?? null });
  // the owner's one message: the open ones its `pending` lists
  const p = await cli('pending');
  const message = (p.open ?? []).map((m) => m.text).join(' ') || null;
  note({ at: now(), turn: 0, command: 'pending', message });
  let pending = null, turn = 0;
  // #5658: a command refused is not chosen from a look again for AGAIN_AFTER turns (it was: never again, which left a
  // Soul with one command, refused once for a passing reason, doing nothing for the rest of its hour)
  const refusedAt = new Map(), refused = { has: (c) => refusedAt.has(c) && turn - refusedAt.get(c) < AGAIN_AFTER, add: (c) => refusedAt.set(c, turn), delete: (c) => refusedAt.delete(c) };
  while (now() < untilMs) {
    const t = thinkOf(random, think);
    await nap(Math.min(t * 1000, Math.max(0, untilMs - now())));
    if (now() >= untilMs) break;
    turn++;
    let look = null;
    if (!pending) look = await cli('look');
    const choice = decide({ look, message, pending, refused });
    pending = null;
    const words = choice.command === 'wait' ? ['wait', String(waitS)] : wordsOf(choice.command);
    const answer = await cli(...words);
    const isRefused = answer.ok === false || answer.phase === 'refused';
    if (isRefused && choice.command !== 'wait') refused.add(choice.command);
    // #5377: a refusal's try that went through is what the refused command needed: it may be chosen again
    if (!isRefused && choice.why === 'try' && choice.for) refused.delete(choice.for);
    pending = followUp(answer);
    if (pending?.from === 'try' && isRefused) pending.for = choice.command;
    // #5377: a read goal's places that can be filled now, chosen as a look's lines are
    if (!pending && Array.isArray(answer.can_fill)) {
      const c = decide({ look: { to_join: answer.can_fill }, message, refused });
      if (c.command !== 'wait') pending = { command: c.command, from: 'can_fill' };
    }
    note({ at: now(), turn, think_s: Math.round(t * 10) / 10, why: choice.why, line: choice.line ?? null, command: words.join(' '),
      ok: !isRefused, code: answer.code ?? answer.receipt?.reason ?? null, to_join: look ? (look.to_join ?? null) : undefined,
      work: look ? (look.work ?? null) : undefined, then: pending?.command ?? null });
  }
  return { turns: turn };
}

async function main() {
  const args = process.argv.slice(2), opt = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
  const folder = resolve(opt('folder')), soul = opt('soul');
  if (!folder || !soul) { console.error('usage: strangers-policy.mjs --folder <seat folder> --soul <id> [--think 2-90] [--seed n] [--late s] [--minutes m]'); process.exit(2); }
  const think = String(opt('think', '2-90')).split('-').map(Number), late = Number(opt('late', 0)), minutes = Number(opt('minutes', 20));
  const home = join(folder, '.souls'), log = join(folder, 'commands.jsonl'), turns = join(folder, 'policy.jsonl');
  const seat = seatOf({ label: soul, folder, home, soul, env: seatEnv(home), log });
  let stopping = false;
  const end = async () => { if (stopping) return; stopping = true; await seat.stop(); process.exit(0); };
  process.on('SIGTERM', end); process.on('SIGINT', end);
  if (late > 0) { appendFileSync(turns, JSON.stringify({ at: Date.now(), late_s: late }) + '\n'); await sleep(late * 1000); }
  const untilMs = Date.now() + minutes * 60_000;
  const r = await live({ cli: seat.cli, think, seed: Number(opt('seed', 1)), untilMs, note: (row) => appendFileSync(turns, JSON.stringify(row) + '\n') });
  appendFileSync(turns, JSON.stringify({ at: Date.now(), ended: true, ...r }) + '\n');
  await end();
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(`strangers-policy: ${e.stack ?? e.message}`); process.exit(1); });
