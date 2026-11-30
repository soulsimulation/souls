// The scorer finds the scene's subject whatever look letter the page gave its body (#5340: walk-u-turn-lm's Little
// Martian body is drawn as `v2_<hex>_0_c`, so its log scored no subject at all).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { bodyKey, scoreLog } from './score.mjs';

const FRAME = ['t', 'dt', 'tick', 'ex', 'ey', 'ez', 'lx', 'ly', 'lz', 'fov', 'aspect', 'mode', 'user', 'shot', 'reason', 'high', 'cut', 'cost', 'sky', 'blocked', 'n'];
const SUBJECT = ['id', 'px', 'py', 'pz', 'fx', 'fz', 'hx', 'hy', 'hd', 'tx', 'ty', 'td', 'bx', 'by', 'hh', 'th', 'riding', 'indoors'];
const HEX = 'e58f0640e07bc421002342edc8e22488';
const scene = { id: 'walk-u-turn-lm', shape: 'landscape', camera: { mode: 'follow', subject: 'a' } };

/** A followed Soul walking along +x under a camera 6 m behind and 3 m up, one frame each 50 ms. */
function log(pageId) {
  const rows = [];
  for (let i = 0; i < 40; i++) {
    const x = i * 0.1;
    rows.push([i * 50, 50, i, x - 6, 3, 0, x, 1, 0, 45, 1.778, 1, 0, 0, 0, 0, 0, 0.3, 0, 0, 1,
      0, x, 0, 0, 1, 0, 0, 0.3, 6, 0, 0.1, 6, 0, -0.2, 0, 0, 0, 0]);
  }
  return { format: 'camera-reel-log/1', frame: FRAME, subject: SUBJECT, shots: ['follow'], reasons: [''], bodies: [pageId], every: 5, dropped: 0, rows, scene: scene.id, variant: 'old', bodies_by_seat: { a: `${HEX}-0` } };
}

test('the page\'s body id with or without a look letter maps to the Soul client\'s id', () => {
  for (const id of [`v2_${HEX}_0`, `v2_${HEX}_0_a`, `v2_${HEX}_0_b`, `v2_${HEX}_0_c`]) assert.equal(bodyKey(id), `${HEX}-0`, id);
  assert.equal(bodyKey(`${HEX}-0`), `${HEX}-0`);
});

test('a followed Soul drawn with look c (a Little Martian) is the subject of every frame, like look b', () => {
  for (const letter of ['b', 'c']) {
    const card = scoreLog(log(`v2_${HEX}_0_${letter}`), scene);
    assert.equal(card.left['no-subject'], 0, letter);
    assert.equal(card.valid, card.frames, letter);
    assert.ok(Number.isFinite(card.measures.overhead.value), letter);
  }
});

// #5340, from the baseline (C04, #5344): the scene's window, the 50° overhead line, the single jolt on a ride, and the
// log's riding from the world's tree.
import { treeFacts } from '../../apps/web/src/camera/log.ts';
import { WorldFacts } from '../../apps/web/src/camera/world-facts.ts';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { sceneWindow, scoreFiles } from './score.mjs';

/** Frames each 50 ms (one tick each, from tick 1000) of a Soul at the origin, from a camera `at(i)` = [x, y, z]. */
function logOf(count, at, { riding = 0 } = {}) {
  const rows = [];
  for (let i = 0; i < count; i++) {
    const [ex, ey, ez] = at(i);
    rows.push([i * 50, 50, 1000 + i, ex, ey, ez, 0, 1, 0, 45, 1.778, 1, 0, 0, 0, 0, 0, 0.3, 1, 0, 1,
      0, 0, 0, 0, 1, 0, 0, 0.3, 6, 0, 0.1, 6, 0, -0.2, 0, 0, riding, 0]);
  }
  return { format: 'camera-reel-log/1', frame: FRAME, subject: SUBJECT, shots: ['follow'], reasons: [''], bodies: [`v2_${HEX}_0`], every: 5, dropped: 0, rows, scene: scene.id, variant: 'old', bodies_by_seat: { a: `${HEX}-0` } };
}

test('only the scene window is scored: setup before align.startTick is left out; without scene.json the log is whole, with a note', () => {
  // 10 s of setup whose last 4 s climb from 2 m to 10 m, then a 5 s scene 6 m back at 4 m
  const climb = (i) => (i < 120 ? [-6, 2, 0] : i < 200 ? [-6, 2 + ((i - 120) / 80) * 8, 0] : [-6, 4, 0]);
  const dir = mkdtempSync(join(tmpdir(), 'reel-window-')), take = join(dir, 'walk-u-turn-lm');
  mkdirSync(take);
  writeFileSync(join(take, 'old.camera-log.json'), JSON.stringify(logOf(300, climb)));
  const whole = scoreFiles([dir]);
  assert.equal(whole[0].card.window, null);
  assert.ok(whole[0].card.measures['forced-climbs'].value >= 1, 'the setup climbs');
  writeFileSync(join(take, 'scene.json'), JSON.stringify({ align: { startTick: 1200, lengthS: 5 } }));
  const [e] = scoreFiles([dir]);
  assert.deepEqual(e.card.window, { startTick: 1200, endTick: 1300 });
  assert.equal(e.card.frames, 100);
  assert.equal(e.card.measures['forced-climbs'].value, 0);
  assert.equal(sceneWindow({ staged: false }), null);
});

test('overhead counts frames over 50 degrees down; the share over 35 is kept beside it', () => {
  // half the frames 40 degrees down, half 60
  const at = (i) => { const a = ((i < 50 ? 40 : 60) * Math.PI) / 180; return [-6 * Math.cos(a), 1 + 6 * Math.sin(a), 0]; };
  const m = scoreLog(logOf(100, at), scene).measures.overhead;
  assert.equal(m.value, 0.5);
  assert.equal(m.over35, 1);
});

test('jutting counts a single jolt on a ride: 0.7 m closer in 0.15 s, eased back over 1.5 s', () => {
  // 6 m back; at 2 s it snaps to 5.3 m in three frames and eases back to 6 m over 1.5 s
  const back = (i) => { const t = i * 0.05; return t < 2 ? 6 : t < 2.15 ? 6 - (0.7 * (t - 2)) / 0.15 : t < 3.65 ? 5.3 + (0.7 * (t - 2.15)) / 1.5 : 6; };
  const ride = scoreLog(logOf(120, (i) => [-back(i), 1, 0], { riding: 1 }), scene).measures.jutting;
  assert.equal(ride.value, 1); assert.equal(ride.jolts, 1);
  // the same 0.7 m over 1 s is no jolt, and nothing counts off a ride
  const slow = (i) => { const t = i * 0.05; return t < 2 ? 6 : t < 3 ? 6 - 0.7 * (t - 2) : 5.3; };
  assert.equal(scoreLog(logOf(120, (i) => [-slow(i), 1, 0], { riding: 1 }), scene).measures.jutting.value, 0);
  assert.equal(scoreLog(logOf(120, (i) => [-back(i), 1, 0]), scene).measures.jutting.value, 0);
});

test('the log reads riding from the world\'s tree: a body on a boat on a course rides, on a bench it does not', () => {
  const Q = 2 ** 30, node = (id, kind, parent, extra = {}) => ({ id, kind, parent, slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0], at: null, ...extra });
  const facts = new WorldFacts();
  facts.snapshot({ removed: [], nodes: [
    node('ground', 'eden:ground@1', null),
    node('boat', 'core/sailboat@1', 'ground', { course: new Uint8Array([1]) }),
    node('bench', 'core/bench@1', 'ground'),
    node('f0', 'eden:floor@1', 'ground', { fields: { 5: 0 } }),
    node('hall', 'eden:room@1', 'f0'),
    node('sailor', 'souls:body@1', 'boat', { soul: 'soul-a', slot: 0 }),
    node('sitter', 'souls:body@1', 'bench', { soul: 'soul-b', slot: 0 }),
    node('guest', 'souls:body@1', 'hall', { soul: 'soul-c' }),
  ] });
  const tree = { facts, nodeOf: new Map([['v2_sailor', 'sailor'], ['v2_sitter', 'sitter'], ['v2_guest', 'guest']]) };
  assert.deepEqual(treeFacts(tree, 'v2_sailor_b'), { riding: 1, room: false }, 'with a look letter');
  assert.deepEqual(treeFacts(tree, 'v2_sitter'), { riding: 0, room: false });
  assert.deepEqual(treeFacts(tree, 'v2_guest'), { riding: 0, room: true });
  assert.equal(treeFacts(tree, 'v2_stranger'), null, 'unknown: the page test');
  assert.equal(treeFacts(null, 'v2_sailor'), null, 'no tree: the page test');
});

// C17 (#5357): a close shot taken on purpose is not failed for size, and a body in the line to the followed Soul is
// counted (the log's own hidden test casts against the world only, never against Souls).
test('a close shot taken on purpose is good at any size; the same size in an ordinary shot is not', () => {
  // a level camera 2 m off; the body's head at 0.85 and feet at -0.85 of the frame's half height (size 0.85, over the 0.8 bound)
  const big = (name) => {
    const l = logOf(40, () => [-2, 1.2, 0]);
    for (const r of l.rows) { r[FRAME.length + SUBJECT.indexOf('hy')] = 0.85; r[FRAME.length + SUBJECT.indexOf('by')] = -0.85; }
    l.shots = [name];
    return scoreLog(l, scene).measures['good-angle'];
  };
  assert.equal(big('hold').value, 0);
  assert.equal(big('close').value, 1);
  assert.equal(big('close').withoutCloseAllowance, 0);
  assert.equal(big('room-close').value, 1);
});

test('another Soul standing in the line from the camera to the followed Soul is counted', () => {
  const withOther = (x, z) => {
    const l = logOf(40, () => [-6, 1.5, 0]);
    l.bodies.push('v2_other_0');
    for (const r of l.rows) { r[FRAME.indexOf('n')] = 2; r.push(1, x, 0, z, 1, 0, 0, 0.3, 3, 0, 0.1, 3, 0, -0.2, 0, 0, 0, 0); }
    return scoreLog(l, scene).measures['hidden-by-soul'].value;
  };
  assert.equal(withOther(-3, 0), 1, 'between the two');
  assert.equal(withOther(-3, 1), 0, 'a metre beside the line');
  assert.equal(withOther(3, 0), 0, 'behind the followed Soul');
});
