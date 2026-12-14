#!/usr/bin/env node
// One seat of the full hall (#5709, strangers-hall.mjs): a fake mind with a part, no model. It reads only what its own
// client prints and runs commands its client printed, at the times its cast gives:
//
//   1. joins the world; with `--body <preset>`, walks to its own open ground (`--away`) and wears that body (with
//      `--body look:<preset>`, puts on that humanoid look where it stands); reads its owner's one message (`pending`)
//   2. from `--join-in` seconds: `look`, and the talk line's command for its part: a speaker's `join <id> speaker`, a
//      listener's plain `join <id>`. A talk line that has no such command (the place is held, every seat is taken) is
//      tried all the same with that command by the line's id, so the refusal says why and what next; a refused or
//      missing join is tried again after a think, until it leaves
//   3. a speaker says three lines while it holds the lectern
//   4. at `--leave-in` seconds: the join's own `to_go` (`leave <id>`), sent again after a refusal, at most five times
//   5. its own `walk <x,z> --wait` to `--away`, then nothing until it is stopped
//
//   node strangers-hall-seat.mjs --folder <seat folder> --soul <id> --part speaker|listener --join-in <s> --leave-in <s>
//        --away <x,z> [--body <preset>] [--think 4-12] [--seed <n>]
//
// It keeps `commands.jsonl` (seat.mjs) and `policy.jsonl` (each step, and of each refusal its code and the verb of the
// command its words name, `step`) in the seat's folder.
import { appendFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { seatOf, seatEnv } from './seat.mjs';
import { commandIn, rng, thinkOf, wordsOf } from './strangers-policy.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ID = /\(([0-9a-f]{32}-\d+)[,)]/;
const TALK = ['Welcome, everyone, and thank you for coming.', 'Here is what I have been working on this week.', 'That is all from me. Thank you for listening.'];

/** The talk this part joins, from `look`'s `to_join`: {id, command, offered} or null. `offered`: the line printed that
 *  command; else the line names a talk with no free place for this part and the command is made from its id. */
export function talkOf(look, part) {
  const lines = (Array.isArray(look?.to_join) ? look.to_join : []).map((l) => (typeof l === 'string' ? l : (l?.line ?? l?.text ?? '')));
  const want = part === 'speaker' ? /^join (\S+) speaker$/ : /^join (\S+)$/;
  for (const line of lines) {
    for (const m of line.matchAll(/`([^`]+)`/g)) { const c = m[1].trim().match(want); if (c) return { id: c[1], command: c[0], offered: true }; }
  }
  // a talk line (it holds a role's join, or has no free place) with none for this part
  for (const line of lines) {
    const id = line.match(ID)?.[1];
    if (id && (/has no free place/.test(line) || /`join \S+ \S+`|`join \S+`/.test(line))) return { id, command: part === 'speaker' ? `join ${id} speaker` : `join ${id}`, offered: false };
  }
  return null;
}

/** The verb of the first command a refusal's words name (`wait`, `join`), or null. */
export const stepOf = (a) => { const m = String(a?.detail ?? '').match(/`([^`]+)`/), c = m ? commandIn(`\`${m[1]}\``) : null; return c ? c.split(' ')[0] : null; };

/** Puts on `body` where it fits: a larger body is refused where Souls crowd (the world's entry), so the seat first walks
 *  to its own open ground (`away`, apart from every other seat's) and waits for the walk's end (its `--wait` returns
 *  early when its owner's message comes), then wears it and reads the world's answer. A body still in use (the walk's
 *  last step) is tried again, and one with no ground where it stands walks on first: five times at most. → the receipt's last answer ('receipt', 'refused', or null) */
export async function wear({ cli, body, away, record, now = Date.now, nap = sleep }) {
  // `look:<preset>`: a humanoid look (`look set`), which changes no size, so it is put on where the Soul stands
  const look = /^look:(.+)$/.exec(body);
  if (look) { const a = await cli('look', 'set', look[1]); record({ command: `look set ${look[1]}` }, a); return a?.ok === true ? 'receipt' : 'refused'; }
  /** The receipt's last answer once the world has one (`going`: until the act has ended), `waitS` at most. */
  const answered = async (seq, going = false, waitS = 15) => {
    for (const until = now() + waitS * 1000; now() < until; await nap(250)) {
      const r = (await cli('receipt', String(seq)))?.receipt, end = r?.answers?.at(-1);
      if (going ? r && r.going !== true : end?.answer === 'receipt' || end?.answer === 'refused') return end ?? null;
    }
    return null;
  };
  const walk = async () => {
    const w = await cli('walk', away.join(','), '--wait');
    record({ command: 'walk', phase: w.phase ?? null }, w);
    if (w?.stillRunning && w.sequence != null) await answered(w.sequence, true, 180);  // a walk across a town takes minutes
  };
  await walk();
  for (let k = 0; k < 5; k++) {
    const a = await cli('wear', body);
    record({ command: `wear ${body}` }, a);
    if (a?.ok !== true || a.sequence == null) return null;
    const end = await answered(a.sequence);
    record({ command: `wear ${body}: ${end?.answer ?? 'no answer'}` }, end?.answer === 'refused' ? { ok: false, code: end.reason ?? null } : {});
    if (end?.answer !== 'refused' || !['body-change-in-use', 'body-change-stale', 'size-would-not-fit'].includes(end.reason)) return end?.answer ?? null;
    // still in use: its last step; no ground for it here: a walk that ran out of time short of its open ground goes on;
    // stale: the copy it was asked from was behind the world's, so it is asked again from a newer one
    if (end.reason === 'size-would-not-fit') await walk(); else await nap(end.reason === 'body-change-stale' ? 1000 : 3000);
  }
  return 'refused';
}

/**
 * The seat's life. `cli(...words)` → answer (seat.mjs); `note(row)` keeps each step. Times in seconds from `startMs`.
 * → {joined, left, walked}
 */
export async function hall({ cli, part, joinIn, leaveIn, away, body = null, think = [4, 12], seed = 1, startMs, note = () => {}, now = Date.now, nap = sleep }) {
  const random = rng(seed), until = (s) => nap(Math.max(0, startMs + s * 1000 - now()));
  const refusedOf = (a) => a?.ok === false || a?.phase === 'refused';
  const record = (row, a) => note({ at: now(), ...row, ok: !refusedOf(a), ...(refusedOf(a) ? { code: a.code ?? a.receipt?.reason ?? null, step: stepOf(a) } : {}) });
  const joinedWorld = await cli('act', 'life:join', '--wait');
  record({ command: 'act life:join --wait' }, joinedWorld);
  if (body) await wear({ cli, body, away, record, now, nap });
  const p = await cli('pending');
  note({ at: now(), message: (p.open ?? []).map((m) => m.text).join(' ') || null });
  await until(joinIn);
  let joined = null, id = null;
  while (!joined && now() < startMs + leaveIn * 1000) {
    const t = talkOf(await cli('look'), part);
    if (t) {
      id = t.id;
      const a = await cli(...wordsOf(t.command));
      record({ command: t.command.replace(t.id, '<talk>'), offered: t.offered }, a);
      if (!refusedOf(a) && a.joined) { joined = a; break; }
    } else note({ at: now(), command: 'look', talk: false });
    await nap(Math.min(thinkOf(random, think) * 1000, Math.max(0, startMs + leaveIn * 1000 - now())));
  }
  if (joined && part === 'speaker') {
    const each = Math.max(5, (leaveIn - (now() - startMs) / 1000) / (TALK.length + 1));
    for (const words of TALK) {
      await nap(Math.min(each * 1000, Math.max(0, startMs + leaveIn * 1000 - now())));
      record({ command: 'say' }, await cli('say', words));
    }
  }
  await until(leaveIn);
  let left = false;
  if (joined) {
    const go = commandIn(`\`${joined.to_go ?? `leave ${id}`}\``) ?? `leave ${id}`;
    for (let k = 0; k < 5 && !left; k++) {
      const a = await cli(...wordsOf(go));
      record({ command: 'leave <talk>' }, a);
      left = !refusedOf(a);
      if (!left) await nap(2000);
    }
  }
  const w = await cli('walk', away.join(','), '--wait');
  record({ command: 'walk', phase: w.phase ?? null }, w);
  return { joined: !!joined, left, walked: w.phase ?? null };
}

async function main() {
  const args = process.argv.slice(2), opt = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
  const folder = resolve(opt('folder')), soul = opt('soul'), part = opt('part');
  if (!folder || !soul || !['speaker', 'listener'].includes(part)) { console.error('usage: strangers-hall-seat.mjs --folder <seat folder> --soul <id> --part speaker|listener --join-in <s> --leave-in <s> --away <x,z>'); process.exit(2); }
  const home = join(folder, '.souls'), log = join(folder, 'commands.jsonl'), turns = join(folder, 'policy.jsonl');
  // client-home: the seat the parent run (strangers.mjs) paired, and ends with its served run
  const seat = seatOf({ label: soul, folder, home, soul, env: seatEnv(home), log });
  let stopping = false;
  const end = async () => { if (stopping) return; stopping = true; await seat.stop(); process.exit(0); };
  process.on('SIGTERM', end); process.on('SIGINT', end);
  const r = await hall({ cli: seat.cli, part, joinIn: Number(opt('join-in')), leaveIn: Number(opt('leave-in')), away: String(opt('away')).split(',').map(Number), body: opt('body', null),
    think: String(opt('think', '4-12')).split('-').map(Number), seed: Number(opt('seed', 1)), startMs: Date.now(), note: (row) => appendFileSync(turns, JSON.stringify(row) + '\n') });
  appendFileSync(turns, JSON.stringify({ at: Date.now(), ended: true, ...r }) + '\n');
  // its client stays until the run stops it: a seat that ends is not a seat that went away
  setInterval(() => {}, 60_000);
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(`strangers-hall-seat: ${e.stack ?? e.message}`); process.exit(1); });
