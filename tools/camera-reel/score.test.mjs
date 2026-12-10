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

// #6505: the Broadcast rundown's yardstick, on a made-up take with a known answer for each row of the table.
test('scoreRundown: each number of the yardstick on a made-up Broadcast take', async () => {
  const { scoreRundown, printRundown } = await import('./score.mjs');
  const id = (n) => `${HEX.slice(0, 31)}${n}-1`, page = (n) => `v2_${HEX.slice(0, 31)}${n}_1_a`;
  const scene = { id: 'made-up', length_s: 100, souls: ['a', 'b', 'c', 'd'],
    steps: [{ t: 10, who: 'a', cmd: ['act', 'wave'], event: 'chat' }, { t: 20, who: 'c', cmd: ['act', 'walk:1,1'], event: 'run' }, { t: 60, who: 'd', cmd: ['act', 'dance'], event: 'game' }],
    events: [{ name: 'chat', tier: 1, souls: ['a', 'b'], from: 10, to: 50 }, { name: 'run', tier: 2, souls: ['c'], from: 20, to: 60 }, { name: 'game', tier: 1, souls: ['d'], from: 60, to: 90 }] };
  const record = { startMs: 1_000_000, bodies_by_seat: { a: id(1), b: id(2), c: id(3), d: id(4) },
    commands: [{ step: 0, who: 'a', words: [], answer: { ok: true } }, { step: 1, who: 'c', words: [], answer: { ok: true } }, { step: 2, who: 'd', words: [], answer: { ok: false, code: 'act.not-here' } }] };
  // the same side of the subject for every shot of `k1`; the view and `k2` from elsewhere
  const shot = (t0, t1, key, souls, scale, move, cut, eye = [10, 2, 0]) => ({ t0: 1000 + t0, t1: 1000 + t1, cut, key, tier: null, why: '', souls: souls.map(page), things: [], scale, move, eye0: eye, look0: [0, 1, 0], eye1: eye, look1: [0, 1, 0] });
  const rundown = { cost: [1, 2, 3, 4], rundown: [
    shot(-5, 0, 'view:homes', [], 'A', 'orbit', true, [0, 40, 30]),
    shot(0, 12, 'view:commons', [], 'A', 'flyover', false, [0, 40, 30]),
    shot(12, 20, 'k1', [1, 2], 'M', 'still', true),
    shot(20, 22, 'k2', [3], 'W', 'still', true, [0, 2, 10]),
    shot(22, 40, 'k1', [1], 'M', 'still', true),
    shot(40, 75, 'k2', [3], 'C', 'track', true, [0, 2, 10]),
    shot(75, 100, 'k1', [1], 'M', 'still', false)] };
  const c = scoreRundown(rundown, scene, record);
  assert.equal(c.shots, 6);
  assert.deepEqual(c.notStaged, [{ name: 'game', why: 'refused: act.not-here' }]);
  assert.equal(c.socialShare, 26 / 40, 'a or b on screen 26 s of the 40 s the chat is live (the refused game is not live)');
  assert.deepEqual(c.cover, [{ name: 'chat', s: 2 }, { name: 'run', s: 20 }], 'the 2 s shot of c does not cover the run');
  assert.equal(c.coverMedian, 2); assert.equal(c.coverWithin15, 0.5);
  assert.equal(c.repeats, 2, 'k1 at M from the same side twice more');
  assert.equal(c.earlyReturns, 2, 'c back after 18 s, a back after 35 s, nothing of theirs beginning between');
  assert.deepEqual(c.scaleMix, { AW: 2 / 6, M: 3 / 6, C: 1 / 6, threes: 0 });
  assert.deepEqual([c.moving.shots, c.moving.air, c.moving.stillThrees], [2 / 6, 0.47, 1]);
  assert.deepEqual(c.cast, { shown: 0.75, air: { a: 0.51, b: 0.08, c: 0.37, d: 0 } });
  assert.deepEqual([c.cutsUnder6, c.over30], [1, 1]);
  assert.deepEqual(c.cost, { mean: 2.5, p95: 4, frames: 4 });
  assert.deepEqual(c.rundown, { records: 7, gaps: 0, overlaps: 0, unscaled: 0, unmoved: 0 });
  assert.match(printRundown({ new: c }), /Social share\s+65\.0% of 40 s/);

  // #6977: a record that opens with no cut on the same key, at the scale and side of the one before it (a move out of
  // it, measured before it lands), is that shot going on: neither a repeat nor a shot of the index. A cut back to the
  // same framing still is one.
  const going = { cost: [], rundown: [
    shot(0, 10, 'k1', [1], 'C', 'push-in', true),
    shot(10, 20, 'k1', [1], 'C', 'pull-out', false),
    shot(20, 30, 'k2', [3], 'M', 'still', true, [0, 2, 10]),
    shot(30, 40, 'k1', [1], 'C', 'still', true)] };
  const g = scoreRundown(going, scene, record);
  assert.deepEqual([g.shots, g.goingOn, g.repeats, g.repeatIndex], [4, 1, 1, 1 / 3]);
});

test('the live yardstick scene: every event begun by one step of its first Soul, inside the scene, tier 1 or 2', async () => {
  const { loadCatalogue } = await import('./score.mjs');
  const scene = loadCatalogue().scenes.find((s) => s.id === 'broadcast-live-eden');
  assert.equal(scene.events.length, 7);
  for (const e of scene.events) {
    // (#7704: the ride is boarded as setup's last step, when the balloon is at its stop, and recording starts at its
    // take-off: its step is setup's, at the scene's start)
    const steps = [...scene.steps.filter((s) => s.event === e.name), ...scene.setup.filter((s) => s.event === e.name).map((s) => ({ ...s, t: 0 }))];
    assert.equal(steps.length, 1, e.name);
    assert.ok(e.souls.includes(steps[0].who) && e.souls.every((s) => scene.souls.includes(s)), e.name);
    assert.ok([1, 2].includes(e.tier) && e.from === steps[0].t && e.from < e.to && e.to <= scene.length_s, e.name);
  }
});
