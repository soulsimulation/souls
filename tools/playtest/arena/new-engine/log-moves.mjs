#!/usr/bin/env node
// SMOKE: NOT A RESULT. The moves reader (run-end.mjs `follow`) on stopped worlds' own logs (#5442). It starts nothing
// and writes nothing. A log holds every entry, and a record only for a tick in which something was answered, changed or
// moved (worldd's clock). A body's row (`BODIES`) is written whenever its pose changes, so a tick with no record
// changed none of what is read here (READ). The readings counted below are the records there are, never ticks.
//
// 1. The raise check's three kept logs, against answers set before this reader saw them (KNOWN, from 7289142973).
// 2. The smoke run's log: every named move and what that Soul held, every Soul taken out of a crew, and what was read
//    of the cut-off Soul's crew, hold, part and place in each record from its client going away to its coming back.
//
// It reads four logs under `$FARM_DATA` (`rc1/<n>/w/world/log`, `SMOKE/1/world/world/log`) and, from the smoke run's
// results, only the cut-off Soul's id, body, place, crew and part before the cut, and when the world said its client
// went and came back. Each log's SHA-256 is taken before and after. It prints ids (shortened), places, numbers and
// words that are in the engine's source.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { decode } from '../../../../apps/web/src/v2-engine/source/profile.ts';
import { namesInSource } from '../../rack-bay/raise-check.mjs';
import { follow } from './run-end.mjs';
import { SMOKE } from './strangers.mjs';
import { TICKS, records } from './world-log.mjs';

const BODIES = 4, TICK = 5;
const num = (v) => (typeof v === 'bigint' ? Number(v) : v);
const key = (v) => (Array.isArray(v) && v[0] instanceof Uint8Array ? `${Buffer.from(v[0]).toString('hex')}.${num(v[1])}` : null);

/**
 * A log's moves by `follow`, and the state of what is watched at each record. `watch`: {bodies, crew, part}: each
 * body's place, whether it is a member of the crew and what it holds, and what the part is in. `each(tick, state)` is
 * called after each tick's record. → {read, why, parts, entries, leftBytes, moves, gone, end: the last state}
 */
export function readMoves(bytes, codes, watch, each = () => {}) {
  const f = follow(codes), places = new Map();
  let parts = 0, entries = 0, leftBytes = 0, partIn = null, end = null;
  const pose = (p) => { if (p instanceof Map && key(p.get(1)?.[0])) partIn = key(p.get(1)[0]); else throw new Error('a pose'); };
  try {
    for (const bytesOf of records(bytes, (n) => { leftBytes = n; })) {
      const r = decode(bytesOf);
      if (r.get(0) === 'souls:input') continue;
      const list = r.get(2) ?? [];
      f.take(parts++, list);
      for (const e of list) {
        entries++;
        for (const c of e.get(7) ?? []) {
          const kind = num(c.get(1));
          if (key(c.get(2)) !== watch.part) continue;
          if (kind === 1 || kind === 3) pose(c.get(4));   // made, or given another parent
          if (kind === 2) partIn = 'removed';
        }
        const t = e.get(9);
        if (t instanceof Map && num(t.get(1)) === 1 && key(t.get(3)) === watch.part) pose(t.get(6));
      }
      const rows = new Set();
      for (const row of r.get(BODIES) ?? []) { const id = key(row[0]), at = row[1]?.get?.(2); if (watch.bodies.includes(id)) { places.set(id, at.map(num)); rows.add(id); } }
      if (!r.has(TICK)) continue;
      end = Object.fromEntries(watch.bodies.map((b) => [b, { place: places.get(b) ?? null, row: rows.has(b), member: f.isMember(watch.crew, b), partIn,
        holds: f.holding(b).map((h) => ({ crew: h.crew, part: h.part, phase: codes.has(h.phase) ? h.phase : 'other' })) }]));
      each(num(r.get(TICK)), end);
    }
  } catch { return { read: false, why: 'not read: a record, a place or a parent could not be read', parts, entries }; }
  return f.fault ? { read: false, why: `not read: ${f.fault}`, parts, entries } : { read: true, parts, entries, leftBytes, moves: f.moves, gone: f.gone, end };
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** What was read of one Soul in each record from `from` (its client went) until `to` (it came back), and for 10 s
 *  after, against the last record before `from`. A thing not known before can't be the same: it is "not read". */
export function gapReader(body, from, to) {
  const FIELDS = ['member', 'holds', 'partIn', 'place'];
  const span = () => ({ records: 0, bodyRows: 0, same: Object.fromEntries(FIELDS.map((k) => [k, 0])), firstDifferent: {} });
  const out = { before: null, away: span(), after10s: span() };
  out.each = (tick, state) => {
    const s = state[body];
    if (tick < from) { out.before = { tick, member: s.member, holds: s.holds, partIn: s.partIn, place: s.place }; return; }
    const to10 = to + 10 * TICKS, x = tick < to ? out.away : tick < to10 ? out.after10s : null;
    if (!x) return;
    x.records++;
    if (s.row) x.bodyRows++;
    for (const k of FIELDS) {
      const known = out.before && out.before[k] !== null && out.before[k] !== undefined && !(k === 'holds' && !out.before.holds.length);
      if (!known) x.same[k] = 'not read';
      else if (same(s[k], out.before[k])) x.same[k]++;
      else x.firstDifferent[k] ??= { secondsAfterItWent: Math.round(((tick - from) / TICKS) * 100) / 100, now: s[k] };
    }
  };
  return out;
}

const F = 'cd5ce79e0e0cf90b312c5ba60b941f58', A = '8f5a1d0180f1e961c27b2d9d9264a1f5.0', B = '8f5a1d0180f1e961c27b2d9d9264a1f5.2', CREW = 'bffce0664862927cd490306384c8a810.0';
const HELD = [{ crew: CREW, part: `${F}.750`, phase: 'souls:held' }];
/** The raise check's published ends: its places at rest, its crew, its holders and where its frame was. */
export const KNOWN = {
  1: { partIn: `${F}.3`, a: [4959500, 0, 5604000], b: [3040500, 0, 5604000], member: true, holds: HELD },
  2: { partIn: `${F}.1`, a: [6498787, 0, 1900038], b: [2970013, 0, 7354000], member: false, holds: [] },
  3: { partIn: `${F}.3`, a: [4959500, 0, 5604000], b: [3040500, 0, 5604000], member: true, holds: HELD },
};
/** Whether a raise check log's end is its known answer: read whole, no named move, nobody taken out of a crew. A crew
 *  that ended has no members (world 2): its bodies are then not known members of it. */
export function asKnown(got, want) {
  const one = (body, place) => { const s = got.end?.[body]; return Boolean(s) && same(s.place, place) && s.partIn === want.partIn && same(s.holds, want.holds) && (want.member ? s.member === true : s.member !== true); };
  return got.read === true && got.leftBytes === 0 && got.moves.length === 0 && got.gone.length === 0 && one(A, want.a) && one(B, want.b);
}

function main() {
  const say = (s) => console.log(`${SMOKE} | ${s}`), codes = namesInSource(), root = process.env.FARM_DATA;
  const logs = { 1: 'rc1/1/w/world/log', 2: 'rc1/2/w/world/log', 3: 'rc1/3/w/world/log', smoke: 'SMOKE/1/world/world/log' };
  const read = (n) => readFileSync(join(root, logs[n])), hash = (b) => createHash('sha256').update(b).digest('hex');
  const short = (id) => String(id).replace(/\b([0-9a-f]{2})[0-9a-f]{30}\./g, '$1:');
  const before = {}, bytes = {};
  for (const n of Object.keys(logs)) { bytes[n] = read(n); before[n] = hash(bytes[n]); }
  let wrong = 0;
  for (const [n, want] of Object.entries(KNOWN)) {
    const got = readMoves(bytes[n], codes, { bodies: [A, B], crew: CREW, part: `${F}.750` }), ok = asKnown(got, want);
    if (!ok) wrong++;
    say(`raise check world ${n}: ${ok ? 'as known' : 'NOT as known'}: ${short(JSON.stringify(got))}`);
  }
  say(`known answers: ${3 - wrong} of 3`);
  if (wrong) say('the reader isn\'t trusted, so the smoke run\'s log isn\'t read: its moves are "not read"');
  else {
    const out = JSON.parse(readFileSync(join(root, 'SMOKE/1/SMOKE-NOT-A-RESULT.json'), 'utf8'));
    const was = out.disconnectedSoul?.[0], soul = out.soulIds?.[out.events?.disconnect?.seat], rows = (out.worldLog?.presence ?? []).filter((p) => p.soul === soul);
    const went = rows.findIndex((p) => !p.here), from = rows[went]?.tick, to = rows[went + 1]?.here ? rows[went + 1].tick : undefined;
    const ids = [was?.body, was?.inCrews?.[0], was?.holds?.[0]?.part];
    if (!Number.isInteger(from) || !Number.isInteger(to) || ids.some((x) => !/^[0-9a-f]{32}\.\d+$/.test(x ?? ''))) { say('the cut-off Soul: not read (its ids or its times aren\'t in the results)'); wrong++; } else {
      const gap = gapReader(ids[0], from, to), got = readMoves(bytes.smoke, codes, { bodies: [ids[0]], crew: ids[1], part: ids[2] }, gap.each);
      if (!got.read) { say(`the smoke run's log: ${got.why}`); wrong++; } else {
        say(`REPORT FIRST: named moves by the world in the whole run: ${short(JSON.stringify(got.moves))}; Souls it took out of a crew: ${short(JSON.stringify(got.gone))}; ${got.parts} parts and ${got.entries} entries read, ${got.leftBytes} bytes left`);
        const agrees = gap.before && same(gap.before.place, was.at) && gap.before.member === true && gap.before.holds.length === 1 && gap.before.holds[0].crew === ids[1] && gap.before.holds[0].part === ids[2];
        say(`just before its client went, the log and the stream ${agrees ? 'agree on its place, crew and part' : 'DO NOT AGREE'}: ${short(JSON.stringify({ log: gap.before, stream: { at: was.at, crew: ids[1], part: ids[2] } }))}`);
        say(`while its client was away (${(to - from) / TICKS} s, ${to - from} ticks): ${short(JSON.stringify(gap.away))}`);
        say(`in the 10 s after it came back: ${short(JSON.stringify(gap.after10s))}`);
        if (!agrees) wrong++;
      }
    }
  }
  for (const n of Object.keys(logs)) { const after = hash(read(n)); if (after !== before[n]) wrong++; say(`log ${n}: SHA-256 before ${before[n]}, after ${after}: ${after === before[n] ? 'the same' : 'CHANGED'}`); }
  process.exit(wrong ? 1 : 0);
}

if (isMain(import.meta.url)) main();
