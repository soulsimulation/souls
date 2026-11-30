#!/usr/bin/env node
// SMOKE: NOT A RESULT. Why the smoke run's reader of the world's moves stopped (#5442). It starts nothing and writes
// nothing. It reads two things the run kept: the reader's own fixed words in the results, and the stopped world's own
// log, whose entries it gives to the same reader one at a time. Of the first entry that stops the reader, it prints
// only the kind of error, the entry's field numbers, its change types, its event names that are in the source, and the
// kind (never the value) of each field of those changes. `$FARM_DATA/SMOKE/1` is the only folder it reads.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { decode } from '../../../../apps/web/src/v2-engine/source/profile.ts';
import { carryChanges } from '../../../../apps/web/src/v2-engine/source/carry-fields.ts';
import { factsIn, namesInSource } from '../../rack-bay/raise-check.mjs';
import { follow } from './run-end.mjs';
import { SMOKE } from './strangers.mjs';
import { records } from './world-log.mjs';

const say = (s) => console.log(`${SMOKE} | ${s}`), dir = join(process.env.FARM_DATA, 'SMOKE/1'), codes = namesInSource();
const kindOf = (v) => (v instanceof Uint8Array ? `bytes(${v.length})` : Array.isArray(v) ? `array(${v.length})` : v instanceof Map ? `map{${[...v.keys()].join(',')}}` : typeof v);
const shape = (m) => (m instanceof Map ? Object.fromEntries([...m].map(([k, v]) => [k, kindOf(v)])) : kindOf(m));
const FIXED = /^(?:carry-record: [a-z0-9 ]+|Cannot read properties of (?:undefined|null) \(reading '[A-Za-z]+'\)|[A-Za-z.?() ]+ is not (?:a function|iterable|a function or its return value is not iterable)|a step-aside's field 3 is not its entry's node|a (?:move|member gone) names nobody)$/;
const error = (e) => `${['TypeError', 'RangeError', 'Error'].includes(e.name) ? e.name : 'another error'}: ${FIXED.test(e.message) ? e.message : 'its words not kept'}`;

const out = JSON.parse(readFileSync(join(dir, 'SMOKE-NOT-A-RESULT.json'), 'utf8'));
for (const when of ['endBeforeSeats', 'end']) {
  const why = out[when]?.worldMoves?.why;
  say(`${when}: ${/^not read: (?:part \d+ of the stream could not be read|parts \d+ to -?\d+ of the stream were not seen|a part of the stream could not be read|no part of the stream was played)$/.exec(why ?? '')?.[0] ?? 'other words'}`);
}
let part = 0, entries = 0, stopped = 0;
const f = follow(codes);
for (const bytes of records(readFileSync(join(dir, 'world/world/log')))) {
  const r = decode(bytes);
  if (r.get(0) === 'souls:input') continue;
  const list = r.get(2) ?? [];
  f.take(part++, list);
  for (const e of list) {
    entries++;
    for (const [name, read] of [['carryChanges', () => carryChanges([e])], ['factsIn', () => factsIn([e], codes)]]) {
      try { read(); } catch (x) {
        stopped++;
        if (stopped <= 3) say(`${name} on part ${part - 1}: ${error(x)}; the entry's fields: ${JSON.stringify(shape(e))}; its events: ${JSON.stringify((e.get(8) ?? []).map((ev) => (codes.has(ev.get(1)) ? ev.get(1) : 'other')))}; its changes: ${JSON.stringify((e.get(7) ?? []).map((c) => ({ type: typeof c.get(1) === 'number' ? c.get(1) : 'other', fields: shape(c), second: shape(c.get(2)) })))}`);
      }
    }
  }
}
say(`the world's log: ${part} parts and ${entries} entries; ${stopped} reads stopped; the followed reader: ${/^part \d+ of the stream could not be read$/.test(f.fault ?? '') ? f.fault : f.fault === null ? 'no fault' : 'another fault'}; ${f.moves.length} named moves`);
