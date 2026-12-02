#!/usr/bin/env node
// The world-log reader's known answers on real logs: the raise check's three kept worlds, whose
// commands and answers were kept by that check's own allowlist. Set before the reader was ever given a real log:
//   - each log reads whole, with nothing left at its end, and says both Souls' clients came;
//   - worlds 1 and 2 refused nothing (every step was taken the first time);
//   - world 3 refused one thing: one Soul's `activity:leave`, `support.holders`, in these words.
// Supply --dir for an ignored local capture directory containing 1, 2 and 3.
// It reads only those explicitly selected logs and writes nothing.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import {isMain} from '../../lib/is-main.mjs';
import {REPO_ROOT} from '../../lib/paths.mjs';
import {localOutputPath} from './input-path.mjs';
import { namesInSource } from './raise-check.mjs';
import { readWorldLog } from './world-log.mjs';

const LEAVE = ['would stand held by 1 of the 2 it needs', 'it is joined at 0 on left and 0 on right', 'take it down together first (part:unseat), or leave once another Soul holds it'];
const KNOWN = { 1: [], 2: [], 3: [{ act: 'activity:leave', code: 'support.holders', words: LEAVE }] };

export function checkKnown(dir) {
  dir = localOutputPath(REPO_ROOT, dir);
  const codes = namesInSource();
  let wrong = 0;
  for (const [n, want] of Object.entries(KNOWN)) {
    const path = localOutputPath(REPO_ROOT, join(dir, n, 'w/world/log'));
    const got = readWorldLog(readFileSync(path), {codes});
    const said = (got.refusals ?? []).map(({act, code, words}) => ({act, code, words}));
    const souls = new Set((got.presence ?? []).filter(p => p.here).map(p => p.soul));
    const ok = got.read === true && got.leftBytes === 0 && JSON.stringify(said) === JSON.stringify(want) && souls.size === 2;
    if (!ok) wrong++;
    console.log(`world ${n}: ${ok ? 'as known' : 'NOT as known'} ${JSON.stringify(got)}`);
  }
  console.log(`known answers: ${3 - wrong} of 3`);
  return wrong ? 1 : 0;
}

if (isMain(import.meta.url)) {
  const index = process.argv.indexOf('--dir');
  if (index < 0 || !process.argv[index + 1]) {
    console.error('world-log-known: --dir must name an ignored local capture directory');
    process.exitCode = 2;
  } else {
    try { process.exitCode = checkKnown(process.argv[index + 1]); }
    catch { console.error('world-log-known: selected local logs could not be read'); process.exitCode = 2; }
  }
}
