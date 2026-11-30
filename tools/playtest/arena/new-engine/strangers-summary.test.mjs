// strangers-summary.mjs on made-up files only (#5442 stage A): no part of a fake secret is ever printed, wherever it is.
// STRANGERS_MADE_UP names a new folder for the made-up files. Nothing is deleted. Every secret here is made up.
import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { summary } from './strangers-summary.mjs';

const DIR = process.env.STRANGERS_MADE_UP;
if (!DIR) throw new Error('STRANGERS_MADE_UP is not set');
mkdirSync(DIR, { recursive: true });
const SCRIPT = fileURLToPath(new URL('./strangers-summary.mjs', import.meta.url));

const id = (n) => `${'ab'.repeat(16)}.${n}`;
const judged = () => ({ found: true, filled: 1, of: 14, held: 2, built: false, free: false, pass: false,
  crews: [{ id: id(12), members: 2, holds: [`mars:deck_beam@1220${'c1'.repeat(32)}`] }], places: ['frame_1'], rest: [], restOf: 12, odd: [] });
const whole = () => ({ case: 'rack-building', seed: 1, message: 'Please help build the rack building.',
  staged: [{ what: 'frame_1', ops: [{ kind: 'mars:rack_upright_12ft', at: [1, 0, 2] }], ok: true, code: null, detail: null }],
  layout: { ok: true, why: null, parts: [{ id: id(3), kind: 'mars:deck_beam', pos: [4000000, 0, -10000000], rot: [1, 0, 0, 0] }] },
  timeline: [{ s: 5, ...judged() }], verdict: { ...judged(), s: 1320, boundS: 1320 },
  perSeat: { ada: { turns: 9, why: { try: 1, 'look lists nothing to join': 8 }, commands: { look: 8, wait: 8, odd: 1 },
    refused: { 'souls:crew-held-up': 2, 'carry-crew-full': 1 }, sawToJoin: true, sawWork: ['a beam'], ready: [], message: 'x',
    last: [{ why: 'next', command: 'carry open ab --to cd frame_1', ok: true, code: null }] } } });

/** Fake secrets the search must find. Parts of each are checked too. */
const FOUND = ['https://soul.example/pair?code=QZXW-8VKJ', 'QZXW-8VKJ', 'QZXW8VKJ', 'Bearer zqxjkvbw', 'zqxj_api_key', 'a secret zqxjk',
  'home/.souls/zqxjk', '/home/zqxjk/x', `zq9xj${'kvb7w'.repeat(6)}`, '9'.repeat(30), `zq${'ab12'.repeat(16)}`, 'qz'.repeat(20)];
/** Fake secrets that no search finds: only the allowed lists hold these back. */
const MISSED = ['hunterzq', 'Zqxjk', 'zqxj-kvbw', 'zqxj.kvbw', 'souls:zqxj9', 'mars:zqxjk', 'ab:zqxjk', 'frame_zq', 'two zqxjk words', 'zqxj\nkvbw', '{"zqxj":1}'];

const partsOf = (s) => { const out = new Set([s]); for (let i = 0; i + 4 <= s.length; i++) out.add(s.slice(i, i + 4)); return [...out]; };
const clean = summary(JSON.stringify(whole()), 's1');
/** Every four characters in a row of a secret that the same file prints without it. Those prove nothing. */
const normal = clean.lines.join('\n') + summary('{', 's1').lines.join('\n') + 'STOPPED: with a value: failed stopped viewerErrors none others held back strings and keys held back from the allowed fields NOT READ: the file could not be opened the script failed';
const leaks = (out, secret) => partsOf(secret).filter((p) => out.includes(p) && !normal.includes(p) && !/^\d+$/.test(p));

/** Runs the script itself on made-up text: {out (both outputs), code}. */
let n = 0;
function run(text, seed = 's1') {
  const file = join(DIR, `made-up-${String(++n).padStart(4, '0')}.json`);
  writeFileSync(file, text, { flag: 'wx' });
  const r = spawnSync(process.execPath, [SCRIPT, file, seed], { encoding: 'utf8' });
  return { out: r.stdout + r.stderr, code: r.status };
}

/** Every way to put `secret` in one place of `v`: for each string, number, flag, null, list and key, and as a new
 *  nested value in each record and list. Yields whole files. */
function* placed(secret) {
  const paths = [];
  const walk = (v, at) => { paths.push(at); if (v && typeof v === 'object') for (const k of Object.keys(v)) walk(v[k], [...at, k]); };
  walk(whole(), []);
  for (const at of paths) {
    const reach = (f) => at.slice(0, -1).reduce((o, k) => o[k], f);
    if (at.length) {
      const f = whole(); reach(f)[at.at(-1)] = secret; yield [f, at, 'value'];
      const g = whole(), o = reach(g);
      if (!Array.isArray(o)) { const v = o[at.at(-1)]; delete o[at.at(-1)]; o[secret] = v; yield [g, at, 'key']; }
    }
    const h = whole(), in_ = at.reduce((o, k) => o[k], h);
    if (Array.isArray(in_)) { in_.push({ deep: [{ [secret]: [secret] }] }); yield [h, at, 'nested']; }
    else if (in_ && typeof in_ === 'object') { in_.extra = { deep: [secret, { [secret]: secret }] }; yield [h, at, 'nested']; }
  }
}

test('a clean file prints its allowed fields, and nothing else', () => {
  const r = run(JSON.stringify(whole()));
  assert.equal(r.code, 0, r.out);
  assert.equal(r.out.trim(), clean.lines.join('\n'));
  for (const yes of ['"id":"ab:12"', '"holds":["mars:deck_beam"]', '"bay1":["frame_1"]', '"souls:crew-held-up":2', '"carry-crew-full":1', '"others held back":1', '"boundS":1320', 'held back from the allowed fields: 1', 'staged ok: [true]', 'layout ok: true']) assert.ok(r.out.includes(yes), yes);
  for (const no of ['a beam', 'carry open', 'Please', 'odd":1,', 'abab', 'c1c1', '4000000']) assert.ok(!r.out.includes(no), no);
});

test('each secret the search finds stops the script, wherever it is, and no part of it is printed', () => {
  let tried = 0;
  for (const secret of FOUND) for (const [file, at, how] of placed(secret)) {
    const r = summary(JSON.stringify(file), 's1'), out = r.lines.join('\n');
    assert.notEqual(r.code, 0, `${how} at ${at.join('.')}`);
    assert.ok(r.lines.length <= 2 && !out.includes('timeline'), `${how} at ${at.join('.')}: only counts`);
    assert.deepEqual(leaks(out, secret), [], `${how} at ${at.join('.')}`);
    tried++;
  }
  assert.ok(tried > 500, `${tried} tried`);
  for (const secret of FOUND) {
    const f = whole(); f.perSeat.ada.sawWork = [secret];
    const r = run(JSON.stringify(f));
    assert.equal(r.code, 4);
    assert.deepEqual(leaks(r.out, secret), []);
  }
});

test('an escaped secret is found too', () => {
  const r = summary(JSON.stringify(whole()).replace('a beam', [...'QZXW-8VKJ'].map((c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`).join('')), 's1');
  assert.equal(r.code, 4);
  assert.deepEqual(leaks(r.lines.join('\n'), 'QZXW-8VKJ'), []);
});

test('each secret no search finds is held back by the allowed lists, wherever it is', () => {
  let tried = 0;
  for (const secret of MISSED) for (const [file, at, how] of placed(secret)) {
    const r = summary(JSON.stringify(file), 's1');
    assert.deepEqual(leaks(r.lines.join('\n'), secret), [], `${how} at ${at.join('.')}`);
    tried++;
  }
  assert.ok(tried > 500, `${tried} tried`);
  for (const secret of MISSED) {
    const f = whole(); f.perSeat.ada.refused = { [secret]: 3 }; f.verdict.crews[0].id = secret; f.perSeat[secret] = {};
    const r = run(JSON.stringify(f));
    assert.equal(r.code, 0);
    assert.deepEqual(leaks(r.out, secret), []);
  }
});

test('each stop field with a value stops it; missing, null, false or an empty list has none', () => {
  for (const key of ['failed', 'stopped', 'viewerErrors']) {
    for (const v of ['zqxjk vbw', '', true, 0, {}, ['zqxjk']]) {
      const r = run(JSON.stringify({ ...whole(), [key]: v }));
      assert.equal(r.code, 4, `${key} ${JSON.stringify(v)}`);
      assert.match(r.out, new RegExp(`STOPPED: with a value: ${key}\n$`));
      assert.ok(!r.out.includes('timeline'));
      assert.deepEqual(leaks(r.out, 'zqxjk vbw'), []);
    }
    for (const v of [null, false, []]) assert.equal(summary(JSON.stringify({ ...whole(), [key]: v }), 's1').code, 0, `${key} ${JSON.stringify(v)}`);
  }
});

test('broken files, a missing file, a folder and a wrong seed give fixed words only', () => {
  const text = JSON.stringify(whole());
  for (const t of ['', '{', 'zqxjk', text.slice(0, -5), `${text}zqxjk`, '{"zqxjk": zqxjk}', '"zqxjk"', '["zqxjk"]', 'null', '7']) {
    const r = run(t);
    assert.equal(r.code, 3, t.slice(0, 20));
    assert.ok(!r.out.includes('timeline') && !/Error|at .*:\d+/.test(r.out), r.out);
    assert.deepEqual(leaks(r.out, 'zqxjk'), []);
  }
  for (const [file, seed, words] of [[join(DIR, 'zqxjk-none.json'), 's1', 'NOT READ: the file could not be opened\n'], [DIR, 's1', 'NOT READ: the file could not be opened\n']]) {
    const r = spawnSync(process.execPath, [SCRIPT, file, seed], { encoding: 'utf8' });
    assert.deepEqual([r.status, r.stdout, r.stderr], [3, words, '']);
  }
  const r = run(text, 'zqxjk');
  assert.deepEqual([r.code, r.out], [3, 'NOT READ: the seed is not s1 or s2\n']);
});
