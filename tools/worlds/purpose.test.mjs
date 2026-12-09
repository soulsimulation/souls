// The purpose audit on a small world written here (#7200): a template, a batch, a map, four entries, a scenery list
// and an every-act table.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { audit, markdown, ownEntryName, readEntries, readScenery } from './purpose.mjs';
import sceneryList from './scenery.json' with { type: 'json' };

const entry = (kind, forms = {}, extra = {}) => ({ format: 'souls-entry/1', kind, owner: 'thing', forms, ...extra });
const act = (who = 'anyone') => ({ who, starts: 'act', needs: [], steps: [], effects: [] });

function kindsDir() {
  const dir = mkdtempSync(join(tmpdir(), 'purpose-kinds-'));
  const put = (family, name, e) => { mkdirSync(join(dir, family), { recursive: true }); writeFileSync(join(dir, family, `${name}.json`), JSON.stringify(e)); };
  put('furniture', 'table', entry('eden:table', { wipe: act(), drift: { who: 'world', starts: 'timer' } }));
  put('seating', 'chair', entry('eden:chair', { sit: act(), pull_out: act() }));
  put('guestbook', 'guestbook', entry('eden:guestbook', {}, { children: { line: { kind: 'eden:guestbook_line', most: 4 } } }));
  put('guestbook', 'guestbook_line', entry('eden:guestbook_line', { sign: act() }));
  put('lights', 'lamp_post', entry('eden:lamp_post'));
  put('games', 'kite', entry('eden:kite', { fly: act() }));
  return dir;
}

const tpl = { schema: 'genesis/1', batches: [{ group: 'tiny', ops: [
  { op: 'define', def: { name: 'tiny-hut', version: 1 } },
  { op: 'place', def: 'tiny-hut@1', name: 'hut', p: [0, 0], tmp: '$h' },
  { op: 'place', def: 'core/table@1', name: 'table-1', in: { parent: '$h' }, p: [0, 0, 0] },
  { op: 'place', def: 'core/chair@1', name: 'chair-1', in: { parent: 'hut/table-1' }, p: [0, 0, 0] },
  { op: 'place', def: 'core/chair@1', name: 'chair-2', in: { parent: '$h' }, p: [0, 0, 0] },
  { op: 'place', def: 'core/lamp-post@1', name: 'lamp', p: [5, 5] },
  { op: 'place', def: 'core/duck@1', name: 'duck', p: [9, 9] },
] }] };
const batch = { file: 'tiny/batch.json', batch: { schema: 'souls-named-batch/1', world: 'tiny', ops: [
  { op: 'place', name: 'book', kind: 'eden:guestbook', in: 'hut/Room', at: [0, 0, 0] },
  { op: 'remove', node: 'hut/chair-2' },
  { op: 'move', node: 'lamp', at: [6, 6, 0] },
] } };
const map = { rows: [{ def: 'tiny-hut@1', entry: 'eden:hut' }] };
const scenery = { scenery: [{ entry: 'eden:lamp_post', class: 'structure', why: 'street lighting' }, { def: 'tiny-hut@1', class: 'structure', why: 'a building' }] };
const acts = { rows: [
  { kind: 'eden:table', act: 'wipe', result: 'done' },
  { kind: 'eden:chair', act: 'sit', result: 'defect', why: 'hang' },
  { kind: 'eden:chair', act: 'pull_out', result: 'refused', code: 'slot_taken' },
] };

test('a def is named as the importer names it', () => {
  assert.equal(ownEntryName('core/floor-lamp@2'), 'eden:floor_lamp');
  assert.equal(ownEntryName('eden-sleeping-mat@1'), 'eden:sleeping_mat');
  assert.equal(ownEntryName('tiny-hut@1'), 'eden:tiny_hut');
});

test('entries: own acts a Soul can start, and its children\'s', () => {
  const e = readEntries(kindsDir());
  assert.deepEqual(e.get('eden:table').acts, [{ act: 'wipe', kind: 'eden:table' }], 'a world timer is not an act');
  assert.deepEqual(e.get('eden:guestbook').acts, [{ act: 'sign', kind: 'eden:guestbook_line' }]);
  assert.deepEqual(e.get('eden:lamp_post').acts, []);
});

test('both tables and the two numbers on a small world', () => {
  const r = audit({ tpl, batches: [batch], map, entries: readEntries(kindsDir()), scenery, acts });
  const def = Object.fromEntries(r.byDef.map((d) => [d.def, d]));
  assert.equal(r.summary.placed, 6, 'six placed, one placed by the batch, one removed');
  assert.equal(r.summary.removedByBatches, 1);
  assert.deepEqual(r.ignoredOps, { move: 1 });
  assert.equal(def['core/chair@1'].placed, 1);
  assert.equal(def['tiny-hut@1'].entry, null, 'its map names an entry that is not written');
  assert.deepEqual(def['tiny-hut@1'].scenery, { class: 'structure', why: 'a building' });
  assert.equal(def['core/duck@1'].entry, null);
  assert.deepEqual(def['core/chair@1'].acts.map((a) => a.tried.result), ['refused', 'defect']);
  assert.deepEqual(def['eden:guestbook'].acts, [{ act: 'sign', kind: 'eden:guestbook_line', tried: { result: 'not-tried' } }]);
  // purpose: not scenery are table, chair, duck, guestbook (4); offering: table, chair, guestbook; proven: table, chair
  assert.deepEqual(r.summary.purpose, { of: 4, offer: 3, share: 75, proven: 2, provenShare: 50, none: 1 });
  assert.deepEqual(r.summary.acts, { of: 4, done: 1, refused: 1, defect: 1, 'not-tried': 1 });
  // coverage: entries with acts are table, chair, guestbook, guestbook_line, kite (5); placed table, chair, guestbook
  assert.deepEqual(r.summary.coverage, { of: 5, placed: 3, share: 60, entries: 6, entriesPlaced: 4 });
  const byEntry = Object.fromEntries(r.byEntry.map((e) => [e.entry, e]));
  assert.deepEqual(byEntry['eden:table'].where, [{ at: 'hut', n: 1 }]);
  assert.deepEqual(byEntry['eden:lamp_post'].where, [{ at: 'ground', n: 1 }]);
  assert.equal(byEntry['eden:kite'].placed, 0);
  assert.deepEqual(r.problems, []);
  const md = markdown(r);
  assert.match(md, /\*\*Purpose:\*\* 3 of 4/);
  assert.match(md, /\| core\/chair@1 \| 1 \| eden:chair \| pull_out \(refused: slot_taken\), sit \(defect: hang\) \|/);
});

test('a path that names no thing, or two, is reported', () => {
  const r = audit({ tpl, batches: [{ file: 'b', batch: { ops: [{ op: 'remove', node: 'hut/nothing' }] } }], map, entries: readEntries(kindsDir()) });
  assert.deepEqual(r.problems, ['b: remove hut/nothing: not found once']);
});

test('the scenery list beside the command is well formed', () => {
  const { problems, byKey } = readScenery(sceneryList);
  assert.deepEqual(problems, []);
  assert.ok(byKey.size > 0);
  assert.deepEqual(readScenery({ scenery: [{ entry: 'eden:x', class: 'furniture', why: 'w' }, { def: 'y@1', class: 'water' }] }).problems,
    ['eden:x: class furniture is not one of structure, ground, water, paths, planting', 'y@1: no reason']);
});
