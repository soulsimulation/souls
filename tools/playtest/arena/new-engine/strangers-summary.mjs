#!/usr/bin/env node
// #5442 stage A: the few fields of a finished run's `strangers.json` that may be printed, and nothing else. It opens one
// file, once, in memory, and writes nothing.
//
//   node strangers-summary.mjs <the exact path of one strangers.json> <s1|s2>
//
// It prints only what is allowed (never "all but"): numbers, true or false, and strings that are in a fixed list below
// or match CODE or ID. Any other string or key is only counted ("held back"). Before any field, the whole file (its
// text, and each key and string in it) is searched for secrets (SECRETS); only counts are printed. If one isn't 0, or
// `failed`, `stopped` or `viewerErrors` has a value, it prints those counts and which of the three have one, and stops.
// One of the three that is missing, null, false or an empty list has no value; anything else, an empty string too, has.
// Each error is one fixed line, with nothing of the file in it, and Node's own error output is never used.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const PLACES = new Set(['frame_1', 'frame_2', 'frame_3', 'stair',
  ...[1, 2].flatMap((b) => [...['low_l', 'low_r', 'high_l', 'high_r'].map((e) => `beam_${b}_${e}`),
    ...[1, 2, 3, 4, 5].map((k) => `joist_${b}_${k}`), `sheet_${b}_1`, `sheet_${b}_2`])]);
const KINDS = new Set(['mars:deck_row_2', 'mars:rack_upright_12ft', 'mars:deck_beam', 'mars:two_by_four',
  'mars:plywood_sheet', 'mars:stair_flight', 'mars:carry_activity']);
const SEATS = ['ada', 'bo', 'cy', 'di', 'ed', 'fy'];
const VERBS = new Set(['act', 'pending', 'look', 'wait', 'join', 'carry', 'part', 'walk', 'leave', 'status', 'events',
  'say', 'raise', 'put', 'take', 'start', 'accept', 'offer', 'together', 'stop']);
const WHYS = new Set(['try', 'next', 'can_fill', 'to_join', 'wanted step for the owner\'s goal', 'read the owner\'s goal',
  'nothing here fits the owner\'s goal', 'look lists nothing to join']);
const CODES = new Set(['carry-load-claimed', 'carry-holding', 'carry-crew-full', 'carry-lifted', 'join-already-in',
  'role-taken', 'object-params', 'in-a-crew', 'unnamed']);
/** A world's code: one of these words, then words of letters only, at most 48 characters. */
const CODE = /^(souls|walk|part|slot|site|carry|crew|move|together|activity|support|act|intent|grip|lift|raise|place)[.:][a-z]{2,12}(-[a-z]{1,12}){0,6}$/;
/** A node's id in the public stream; only its first two digits and its number are printed. */
const ID = /^[0-9a-f]{32}\.(\d{1,9})$/;

/** What is searched for, in text with the world's own ids and the kinds' hashes taken out. */
const SECRETS = {
  links: /[a-z]{2,10}:\/\/|\/pair\b|\?code=|localhost|\b\d{1,3}(\.\d{1,3}){3}\b/gi,
  pairing_codes: /(?<![A-Za-z0-9])([A-Z0-9]{4}[- ][A-Z0-9]{4}|(?=[0-9]*[A-Z])[A-Z0-9]{8})(?![A-Za-z0-9])/g,
  tokens: /token|bearer|authorization|cookie|\beyJ/gi,
  keys: /-----BEGIN|api[_-]?key|secret|passw|credential|\bsk-|mailbox\.key|view\.key/gi,
  paths: /\.souls\b|\.env\b|\/(home|users|root|data|tmp|var)\//gi,
  long_random: /(?=[A-Za-z0-9+/_=-]*[0-9])(?=[A-Za-z0-9+/_=-]*[A-Za-z])[A-Za-z0-9+/_=-]{24,}|[0-9]{24,}|[A-Za-z]{32,}/g,
};
const known = (text) => text.replace(/(?<![0-9A-Za-z])[0-9a-f]{32}[.-]\d{1,9}(?![0-9A-Za-z])/g, '#')
  .replace(/(mars|souls|eden):[a-z0-9_]{1,40}@1220[0-9a-f]{64}(?![0-9A-Za-z])/g, '#');

/** Each key and string in a parsed file. */
function* strings(v) {
  if (typeof v === 'string') yield v;
  else if (Array.isArray(v)) for (const x of v) yield* strings(x);
  else if (v && typeof v === 'object') for (const [k, x] of Object.entries(v)) { yield k; yield* strings(x); }
}

/** A file's text → {lines, code}: what may be printed, and the exit code (0 read, 3 not read, 4 stopped). Never throws. */
export function summary(text, seed) {
  if (!['s1', 's2'].includes(seed)) return { lines: ['NOT READ: the seed is not s1 or s2'], code: 3 };
  const lines = [];
  try {
    let file = null, parsed = false;
    try { file = JSON.parse(text); parsed = true; } catch { /* said below, with nothing of it */ }
    const all = [text, ...(parsed ? strings(file) : [])].map(known);
    const counts = Object.entries(SECRETS).map(([name, re]) => [name, all.reduce((n, s) => n + (s.match(re) ?? []).length, 0)]);
    lines.push(`${seed}: possible secrets, counts only: ${counts.map(([n, c]) => `${n}=${c}`).join(' ')}`);
    if (!parsed || !file || typeof file !== 'object' || Array.isArray(file)) return { lines: [...lines, `${seed}: NOT READ: the file is not a whole record`], code: 3 };
    const has = (v) => !(v === undefined || v === null || v === false || (Array.isArray(v) && !v.length));
    const stops = ['failed', 'stopped', 'viewerErrors'].filter((k) => has(file[k]));
    if (counts.some(([, c]) => c) || stops.length) return { lines: [...lines, `${seed}: STOPPED: with a value: ${stops.join(' ') || 'none'}`], code: 4 };

    let held = 0;
    const hold = () => { held++; return null; };
    const obj = (v) => (v && typeof v === 'object' && !Array.isArray(v) ? v : {});
    const list = (v) => (Array.isArray(v) ? v : []);
    const num = (v) => (typeof v === 'number' && Number.isFinite(v) && Math.abs(v) < 1e7 ? v : v == null ? null : hold());
    const flag = (v) => (typeof v === 'boolean' ? v : v == null ? null : hold());
    const one = (set) => (v) => (typeof v === 'string' && set.has(v) ? v : v == null ? null : hold());
    const kind = (v) => one(KINDS)(typeof v === 'string' ? v.replace(/@1220[0-9a-f]{64}$/, '') : v);
    const id = (v) => { const m = typeof v === 'string' ? ID.exec(v) : null; return m ? `${v.slice(0, 2)}:${m[1]}` : v == null ? null : hold(); };
    const isCode = (k) => k.length <= 48 && (CODES.has(k) || CODE.test(k));
    const tally = (v, ok) => {
      const out = {}; let others = 0;
      for (const [k, n] of Object.entries(obj(v))) { if (ok(k)) out[k] = num(n); else { hold(); others += num(n) ?? 0; } }
      return { ...out, ...(others ? { 'others held back': others } : {}) };
    };
    const shown = (j0) => {
      const j = obj(j0);
      return { s: num(j.s), found: flag(j.found), filled: num(j.filled), of: num(j.of), built: flag(j.built), free: flag(j.free),
        pass: flag(j.pass), members: num(j.held),
        crews: list(j.crews).map((c) => ({ id: id(obj(c).id), members: num(obj(c).members), holds: list(obj(c).holds).map(kind) })),
        bay1: list(j.places).map(one(PLACES)), bay2: list(j.rest).map(one(PLACES)), bay2of: num(j.restOf), odd: list(j.odd).length };
    };
    const say = (what, v) => lines.push(`${seed}: ${what}: ${JSON.stringify(v)}`);
    say('staged ok', list(file.staged).map((s) => flag(obj(s).ok)));
    say('layout ok', flag(obj(file.layout).ok));
    for (const t of list(file.timeline)) say('timeline', shown(t));
    say('verdict', { ...shown(file.verdict), boundS: num(obj(file.verdict).boundS) });
    const per = obj(file.perSeat);
    for (const seat of SEATS) {
      if (!(seat in per)) continue;
      const p = obj(per[seat]);
      say(`seat ${seat}`, { turns: num(p.turns), why: tally(p.why, (k) => WHYS.has(k)), commands: tally(p.commands, (k) => VERBS.has(k)), refused: tally(p.refused, isCode) });
    }
    held += Object.keys(per).filter((k) => !SEATS.includes(k)).length;
    lines.push(`${seed}: strings and keys held back from the allowed fields: ${held}`);
    return { lines, code: 0 };
  } catch { return { lines: [`${seed}: NOT READ: the script failed`], code: 3 }; }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const fail = (why) => { process.stdout.write(`NOT READ: ${why}\n`, () => process.exit(3)); };
  process.on('uncaughtException', () => fail('the script failed'));
  process.on('unhandledRejection', () => fail('the script failed'));
  let text = null;
  try { text = readFileSync(process.argv[2], 'utf8'); } catch { fail('the file could not be opened'); }
  if (text !== null) {
    const r = summary(text, process.argv[3]);
    process.stdout.write(`${r.lines.join('\n')}\n`, () => process.exit(r.code));
  }
}
