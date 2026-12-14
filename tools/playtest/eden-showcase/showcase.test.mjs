import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { APPLY_TRIES, HOLD_S, SHOT_AT_S, actsOf, applyPlan, plansIn, presetsFor, viewsOf, viewsTrack } from './showcase.mjs';

const patches = (folders) => {
  const dir = mkdtempSync(join(tmpdir(), 'showcase-'));
  for (const [f, batch] of Object.entries(folders)) { mkdirSync(join(dir, f)); writeFileSync(join(dir, f, 'batch.json'), JSON.stringify(batch)); }
  return dir;
};
const batch = (views) => ({ schema: 'souls-named-batch/1', ops: [{ op: 'about', node: 'x', title: 'y' }], ...(views ? { views } : {}) });

test('plansIn: the showcase plans in folder order, only one area with --only, never another patch', (t) => {
  const dir = patches({ 'eden-2026-showcase-games-20261205': batch(), 'eden-2026-showcase-dance-hall-20261205': batch(), 'eden-2026-about-20261205': batch() });
  t.after(() => rmSync(dir, { recursive: true }));
  assert.deepEqual(plansIn(dir).map((p) => p.area), ['dance-hall', 'games']);
  assert.deepEqual(plansIn(dir, 'games').map((p) => p.folder), ['eden-2026-showcase-games-20261205']);
  assert.throws(() => plansIn(dir, 'music'), /no plan/);
});

test('viewsOf: each plan\'s views with a file name each; a bad view stops the run', () => {
  const v = { name: 'floor', from: [1, 5, 10], at: [1, 1, 0] };
  const views = viewsOf([{ area: 'dance', folder: 'f', batch: batch([v]) }, { area: 'games', folder: 'g', batch: batch() }]);
  assert.deepEqual(views, [{ area: 'dance', name: 'floor', from: [1, 5, 10], at: [1, 1, 0], fov: 50, file: 'dance-floor.png' }]);
  assert.throws(() => viewsOf([{ area: 'a', folder: 'f', batch: batch([{ ...v, at: [1, 2] }]) }]), /f views\[0\]/);
  assert.throws(() => viewsOf([{ area: 'a', folder: 'f', batch: batch([{ ...v, name: '../x' }]) }]), /views\[0\]/);
});

test('viewsTrack: each view held in turn, its picture taken while it is held', () => {
  const views = [{ from: [0, 5, 10], at: [0, 0, 0], fov: 50 }, { from: [20, 8, 30], at: [20, 1, 0], fov: 40 }];
  const { shot, at } = viewsTrack(views);
  assert.equal(shot.schema, 'souls-shot/1');
  assert.equal(shot.live, true);
  assert.equal(shot.seconds, 2 * HOLD_S);
  assert.deepEqual(at, [SHOT_AT_S, HOLD_S + SHOT_AT_S]);
  const poseAt = (s) => shot.track.samples.reduce((best, p) => (Math.abs(p.t - s) < Math.abs(best.t - s) ? p : best));
  for (const [i, v] of views.entries()) {
    const p = poseAt(at[i]);
    assert.deepEqual(p.position.map((x) => +x.toFixed(6)), v.from);
    assert.deepEqual(p.target.map((x) => +x.toFixed(6)), v.at);
    assert.equal(p.fov, v.fov);
  }
});

test('actsOf: steps for the seeded bodies only', () => {
  assert.equal(actsOf([{ body: 2, do: ['sit:?bench', '--wait'] }, { body: '*', do: ['say', 'hi'] }, { do: ['sleep', 2] }], 2).length, 3);
  assert.equal(actsOf([{ body: 1, do: ['act', 'ring:?bell', '--wait'] }, { do: ['shot'] }], 1).length, 2, 'a shot step names no body (#8130)');
  assert.throws(() => actsOf([{ body: 3, do: ['say', 'hi'] }], 2), /"body" is 1 to 2/);
  assert.throws(() => actsOf([{ body: 1, do: [] }], 2), /"do"/);
  assert.throws(() => actsOf({}, 2), /a JSON list/);
});

test('presetsFor: n different presets spread over the catalogue, never more than it has', () => {
  const catalogue = { bodies: ['m1', 'm2', 'm3', 'm1', 'pip', 'ghost', 'fox', 'owl'].map((preset) => ({ preset })) };
  assert.deepEqual(presetsFor(3, catalogue), ['m1', 'm3', 'ghost']);
  assert.deepEqual(presetsFor(7, catalogue), ['m1', 'm2', 'm3', 'pip', 'ghost', 'fox', 'owl']);
  assert.throws(() => presetsFor(8, catalogue), /7 presets/);
});

test('presetsFor: --presets names the bodies, one per body, each in the catalogue (#5848)', () => {
  const catalogue = { bodies: ['m1', 'm2', 'pip'].map((preset) => ({ preset })) };
  assert.deepEqual(presetsFor(2, catalogue, ['pip', 'm2']), ['pip', 'm2']);
  assert.throws(() => presetsFor(2, catalogue, ['pip']), /--presets/);
  assert.throws(() => presetsFor(1, catalogue, ['owl']), /owl/);
});

test('applyPlan: a plan with ops left (a world too busy to answer in time) is applied again, at most APPLY_TRIES times (#7058)', async () => {
  const answers = (list) => { const sent = []; const god = async (...w) => { sent.push(w); return list[Math.min(sent.length, list.length) - 1]; }; return { god, sent }; };
  const left = { ok: false, counts: { applied: 4, refused: 3, 'parent-unplaced': 1 } }, done = { ok: true, counts: { already: 4, applied: 4 } };
  const a = answers([left, done]);
  const once = await applyPlan(a.god, 'plan.json');
  assert.deepEqual([once.ok, once.tries, a.sent], [true, 2, [['apply-batch', 'plan.json'], ['apply-batch', 'plan.json']]]);
  assert.deepEqual(once.each, [left.counts, done.counts]);
  const b = answers([left]);
  const never = await applyPlan(b.god, 'plan.json');
  assert.deepEqual([never.ok, never.tries, b.sent.length], [false, APPLY_TRIES, APPLY_TRIES]);
  // a file the client cannot read (no counts) is not sent again
  const c = answers([{ ok: false, code: 'named.file' }]);
  assert.deepEqual([(await applyPlan(c.god, 'x.json')).tries, c.sent.length], [1, 1]);
});
