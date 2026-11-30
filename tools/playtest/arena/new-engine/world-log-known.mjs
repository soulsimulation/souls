#!/usr/bin/env node
// The world-log reader's known answers on real logs (#5442): the raise check's three kept worlds (7289142973), whose
// commands and answers were kept by that check's own allowlist. Set before the reader was ever given a real log:
//   - each log reads whole, with nothing left at its end, and says both Souls' clients came;
//   - worlds 1 and 2 refused nothing (every step was taken the first time);
//   - world 3 refused one thing: one Soul's `activity:leave`, `support.holders`, in these words.
// It reads only `$FARM_DATA/rc1/<n>/w/world/log` and prints the reader's kept fields. It writes nothing.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { namesInSource } from '../../rack-bay/raise-check.mjs';
import { readWorldLog } from './world-log.mjs';

const LEAVE = ['would stand held by 1 of the 2 it needs', 'it is joined at 0 on left and 0 on right', 'take it down together first (part:unseat), or leave once another Soul holds it'];
const KNOWN = { 1: [], 2: [], 3: [{ act: 'activity:leave', code: 'support.holders', words: LEAVE }] };

const codes = namesInSource();
let wrong = 0;
for (const [n, want] of Object.entries(KNOWN)) {
  const got = readWorldLog(readFileSync(join(process.env.FARM_DATA, 'rc1', n, 'w/world/log')), { codes });
  const said = (got.refusals ?? []).map(({ act, code, words }) => ({ act, code, words })), souls = new Set((got.presence ?? []).filter((p) => p.here).map((p) => p.soul));
  const ok = got.read === true && got.leftBytes === 0 && JSON.stringify(said) === JSON.stringify(want) && souls.size === 2;
  if (!ok) wrong++;
  console.log(`world ${n}: ${ok ? 'as known' : 'NOT as known'} ${JSON.stringify(got)}`);
}
console.log(`known answers: ${3 - wrong} of 3`);
process.exit(wrong ? 1 : 0);
