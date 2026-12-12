// Looks T1 (#7423): heights 1.50–2.00 m, thin to heavy bodies, face shape, body presets and the seeded spread.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as L from '../src/humanoid/look.ts';
import * as LS from '../src/humanoid/look-seeded.ts';

const range = (k: string) => { const f = L.HUMANOID_PARAMS[k] as {min: number; max: number; default: number}; return [f.min, f.max, f.default]; };
test('ranges: height 1.50–2.00, thin to heavy, face shape; defaults are today\'s body', () => {
  // build, hips and weight maxima are the widest the 0.27 m width bound allows (humanoid-kit.cpu.mjs)
  assert.deepEqual(range('height'), [1.5, 2, 1.75]); assert.deepEqual(range('weight'), [0.8, 1.6, 1]); // looks fix round: weight reaches obese (1.6) assert.deepEqual(range('build'), [0.88, 1.1, 1]);
  assert.deepEqual(range('shoulders'), [0.88, 1.15, 1]); assert.deepEqual(range('chest'), [0.88, 1.2, 1]); assert.deepEqual(range('hips'), [0.88, 1.2, 1]);
  assert.deepEqual(range('faceWidth'), [0.88, 1.12, 1]); assert.deepEqual(range('faceLength'), [0.9, 1.1, 1]); assert.deepEqual(range('jaw'), [0.85, 1.15, 1]);
  for (const k of L.FACE_KEYS) assert.ok((L.ADDED_KEYS as readonly string[]).includes(k), k + ' is dropped from the key at its default');
  assert.equal(L.resolveLook({jaw: 1.1234}).jaw, 1.12, 'face shape rounds to 0.01');
  assert.throws(() => L.checkLook({height: 2.01}), L.LookError); assert.throws(() => L.checkLook({jaw: 0.8}), L.LookError);
  assert.notEqual(L.lookKey({faceWidth: 1.1}), L.lookKey({}));
  const p = L.editLook({preset: 'punk'}, {jaw: 1.1}); assert.equal(p.preset, 'punk', 'a face-shape edit keeps a preset'); assert.deepEqual(L.compactLook(p), {preset: 'punk', jaw: 1.1});
});
test('body=<id> sets the five body numbers in one edit; explicit keys win; unknown refused', () => {
  assert.deepEqual(Object.keys(L.BODIES), ['slim', 'average', 'athletic', 'curvy', 'stocky', 'soft', 'heavy']);
  for (const [id, b] of Object.entries(L.BODIES)) { const l = L.editLook({}, {body: id}); for (const [k, v] of Object.entries(b)) assert.equal(l[k as keyof typeof b], v, `${id} ${k}`); assert.deepEqual(L.checkLook(b), b); }
  assert.equal(L.editLook({}, {body: 'heavy', hips: 1.05}).hips, 1.05);
  assert.equal(L.editLook({preset: 'woman'}, {body: 'curvy'}).preset, 'woman', 'a body edit keeps a preset');
  assert.ok(!('body' in L.compactLook(L.editLook({}, {body: 'slim'}))), 'body is not stored');
  assert.throws(() => L.editLook({}, {body: 'huge'}), /body must be one of/);
});
test('describeLook names size and face in words', () => {
  const d = L.describeLook(L.resolveLook({height: 1.95, weight: 1.28, jaw: 1.12, faceWidth: 0.9}));
  for (const w of ['tall, 1.95 m', 'heavy', 'narrow face', 'broad jaw']) assert.ok(d.includes(w), `${w} in ${d}`);
  assert.match(L.describeLook(L.resolveLook({height: 1.55, weight: 0.84})), /short, 1\.55 m, thin/);
});
test('seeded looks spread height, weight, shape and face; masc taller than fem', () => {
  const looks = Array.from({length: 1000}, (_, i) => LS.appearanceFromSeed(i)), mean = (a: number[]) => a.reduce((x, y) => x + y, 0) / a.length;
  const h = (f: string) => looks.filter(l => l.frame === f).map(l => l.height);
  assert.ok(Math.abs(mean(h('masc')) - 1.77) < 0.01 && Math.abs(mean(h('fem')) - 1.65) < 0.01, `means ${mean(h('masc')).toFixed(3)} / ${mean(h('fem')).toFixed(3)}`);
  const w = looks.map(l => l.weight), mid = w.filter(x => x >= 0.9 && x <= 1.15).length / w.length;
  // #7546: a quarter of seeded looks are fuller (to 1.6) and a few slight, so the middle is about two thirds
  assert.ok(mid > 0.6 && mid < 0.8, `weight mostly 0.9–1.15 (${mid})`); assert.ok(w.some(x => x > 1.45) && w.some(x => x < 0.88), 'tails both ways, the full range reached');
  const fuller = looks.filter(l => l.weight > 1.25), slim = looks.filter(l => l.weight < 0.95), avg = (a: L.Look[], k: 'hips' | 'faceWidth') => mean(a.map(l => l[k]));
  assert.ok(avg(fuller, 'hips') > avg(slim, 'hips') + 0.08 && avg(fuller, 'faceWidth') > avg(slim, 'faceWidth') + 0.02, 'girth and face follow weight');
  for (const k of [...L.SHAPE_KEYS, ...L.FACE_KEYS]) { const v = looks.map(l => l[k]); assert.ok(new Set(v).size > 8, k + ' varies'); assert.deepEqual(L.checkLook({[k]: Math.min(...v)}), {[k]: Math.min(...v)}); }
  for (const k of L.FACE_KEYS) assert.ok(looks.every(l => L.checkLook({[k]: l[k]})), k + ' within the def'); // #7546: face shape follows frame and weight, not a flat ±0.06
  assert.ok(mean(looks.filter(l => l.frame === 'masc').map(l => l.shoulders)) > mean(looks.filter(l => l.frame === 'fem').map(l => l.shoulders)) + 0.03, 'shoulders follow frame');
  assert.ok(mean(looks.filter(l => l.frame === 'fem').map(l => l.hips)) > mean(looks.filter(l => l.frame === 'masc').map(l => l.hips)) + 0.04, 'hips follow frame');
});
