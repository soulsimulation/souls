import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { libraryKinds, recordOf } from './addition.mjs';
import { ask as asked, compare, markdown, totals } from './requests.mjs';
import * as sweep from '../every-act.mjs';

const ask = (seat, q) => asked(seat, q, sweep);

const read = (f) => JSON.parse(readFileSync(new URL(f, import.meta.url), 'utf8'));
const addition = read('./addition.json'), set = read('./requests.json'), kinds = libraryKinds();
const added = new Map(addition.kinds.map((k) => [k.kind, recordOf(k, kinds.get(k.from))]));

test('the addition: five to ten kinds, none in the library, each with its old kind\'s acts under its own words', () => {
  assert.ok(added.size >= 5 && added.size <= 10);
  for (const spec of addition.kinds) {
    const r = added.get(spec.kind);
    assert.ok(!kinds.has(spec.kind));
    assert.deepEqual(Object.keys(r.forms).sort(), Object.values(spec.acts).sort());
    for (const key of [r.card.text, r.card.category, ...r.card.synonyms]) assert.ok(r.text[key], `${spec.kind}: ${key} has a text`);
    for (const h of Object.values(r.howtos ?? {})) for (const s of h.steps) assert.ok(r.forms[s.form]);
    for (const f of Object.values(r.forms)) for (const e of f.effects) if (e.change === 'timer') assert.ok(r.forms[e.form]);
  }
  for (const t of addition.things) assert.ok(added.has(t.kind), t.name);
  assert.throws(() => recordOf({ ...addition.kinds[0], acts: { fly: 'fly' } }, kinds.get('eden:bench')), /has no act fly/);
});

test('the requests: each act is one its kind has, and the new ones alone are about added kinds', () => {
  assert.equal(new Set(set.requests.map((q) => q.id)).size, set.requests.length);
  for (const q of set.requests) {
    assert.equal(added.has(q.kind), q.group === 'new', q.id);
    const forms = (added.get(q.kind) ?? kinds.get(q.kind)).forms;
    for (const a of [q.act, q.undo].filter(Boolean)) assert.ok(forms[a], `${q.id}: ${q.kind} has ${a}`);
  }
});

const seatOf = (found, taken) => { const said = []; return { said, cli: async (...w) => { said.push(w.join(' ')); return w[0] === 'find' ? { found, more: 2 } : w[0] === 'look' ? { holding: [] } : w[1]?.startsWith('walk:') || w[1] === taken || w[0] === 'stop' ? { phase: 'done' } : { phase: 'refused', code: 'no-such-act', detail: 'it has no such act' }; } }; };
const q = { id: 'lamp', group: 'old', start: [1, 2], find: 'reading lamp', act: 'switch_on', kind: 'eden:floor_lamp' };

test('ask: goes down the answer in its own order, and the kind meant is only compared', async () => {
  const seat = seatOf([{ id: 'n', kind: 'trial:reading_lamp@1' }, { id: 'o', kind: 'eden:floor_lamp@1' }], 'switch_on:o');
  const r = await ask(seat, q);
  assert.deepEqual([r.shown, r.more, r.rank, r.accepted.place, r.accepted.kind, r.asks, r.errors], [2, 2, 2, 2, 'eden:floor_lamp', 2, { 'no-such-act': 1 }]);
  assert.ok(seat.said.indexOf('act switch_on:n --wait') < seat.said.indexOf('act switch_on:o --wait'));
  assert.ok(!seat.said.some((w) => w.startsWith('act walk:n')), 'no walk of its own unless the act is out of reach');
  const none = await ask(seatOf([], null), q);
  assert.deepEqual([none.completed, none.accepted, none.rank, none.asks], [false, null, null, 0]);
});

test('compare: a case that changed, one that did not, and one whose repeats differ', async () => {
  const old = [{ id: 'o', kind: 'eden:floor_lamp@1' }], both = [{ id: 'n', kind: 'trial:reading_lamp@1' }, ...old];
  const run = async (found, other = found) => ({ rows: [await ask(seatOf(found, 'switch_on:o'), q), await ask(seatOf(other, 'switch_on:o'), { ...q, id: 'same' })] });
  const before = [await run(old), await run(old)], after = [await run(both, old), await run(both, old)];
  assert.deepEqual(compare(before, after).map((c) => [c.id, c.changed, c.unsteady]), [['lamp', true, false], ['same', false, false]]);
  assert.equal(compare([before[0], await run(both)], after)[0].unsteady, true);
  assert.deepEqual([totals(after, 'old').completed, totals(after, 'old').first, totals(after, 'old').own], [4, 2, 4]);
  assert.match(markdown(before, after), /\| lamp \| reading lamp \| 3 → 4 \| 1 → 2 \| eden:floor_lamp \(1\) \| eden:floor_lamp \(2\) \| .*no-such-act ×1 \| changed \|/);
});
