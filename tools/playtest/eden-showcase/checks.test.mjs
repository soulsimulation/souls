// #6217: the showcase's use check (A3) and where check (A2), their pure parts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { placedKinds, verdicts } from './use-check.mjs';
import { accepted, grade, right, sample } from './where-check.mjs';

const plan = (area, ops) => ({ area, batch: { ops } });
const place = (name, kind, title) => ({ op: 'place', name, kind, title });

test('A3: a placed kind passes when find names one and an act of it is done; else it is listed with why', () => {
  const placed = placedKinds([plan('cafe', [place('showcase-cafe-mug', 'test:mug', 'Mug'), place('showcase-cafe-lamp', 'test:lamp', 'Lamp'), { op: 'move', node: 'x' }]),
    plan('library', [place('showcase-library-rug', 'test:rug', 'Rug'), place('showcase-library-ghost', 'test:ghost', 'Ghost')])]);
  assert.deepEqual([...placed.keys()], ['test:mug', 'test:lamp', 'test:rug', 'test:ghost']);
  const catalog = [{ kind: 'test:mug', offers: ['walk', 'take'] }, { kind: 'test:lamp', offers: ['walk', 'switch_on'] }, { kind: 'test:rug', offers: ['walk'] }];
  const rows = [{ kind: 'test:mug', act: 'take', result: 'done', preferred: true },
    { kind: 'test:lamp', act: 'switch_on', result: 'refused', code: 'out-of-reach', notes: ['find "lamp" names no test:lamp'] }];
  const v = Object.fromEntries(verdicts(placed, rows, catalog).map((x) => [x.kind, x]));
  assert.equal(v['test:mug'].verdict, 'pass'); assert.equal(v['test:mug'].own, true);
  assert.deepEqual([v['test:lamp'].verdict, v['test:lamp'].found, v['test:lamp'].why], ['fail', false, 'switch_on: out-of-reach']);
  assert.equal(v['test:rug'].verdict, 'no act');
  assert.deepEqual([v['test:ghost'].verdict, v['test:ghost'].why], ['fail', 'not in the catalog']);
});

test('A2: twenty things across the areas in turn, none whose title another placed thing has', () => {
  const plans = ['a', 'b', 'c'].map((area) => plan(area, Array.from({ length: 10 }, (_, i) => place(`showcase-${area}-${i}`, 'test:x', `${area} thing ${i}`))));
  plans[0].batch.ops.push(place('showcase-a-dup1', 'test:x', 'Twin'), place('showcase-a-dup2', 'test:x', 'twin'));
  const s = sample(plans);
  assert.equal(s.length, 20);
  assert.deepEqual(s.slice(0, 3).map((t) => t.area), ['a', 'b', 'c']);
  assert.ok(!s.some((t) => /twin/i.test(t.title)));
  assert.equal(new Set(s.map((t) => t.name)).size, 20);
});

test('A2: an answer is right when it names one of the thing\'s places, by its name or another name, as whole words', () => {
  const places = [{ name: 'Music Room', other: ['the band room'] }, { name: 'Eden Village Hall' }];
  assert.ok(right('It is in the music room, by the window.', places));
  assert.ok(right("in the Band Room", places));
  assert.ok(right('Eden Village Hall, ground floor', places));
  assert.ok(!right('the musical shop', places));
  assert.ok(!right(null, places));
  const g = grade({ things: [{ title: 'Piano', places: [{ name: 'Music Room', outer: true }] }, { title: 'Drum', places: [{ name: 'Barn', outer: true }] }] }, { Piano: 'music room', Drum: 'the cafe' });
  assert.deepEqual([g.right, g.of, g.pass], [1, 2, false]);
});

test('A2: the outer place is always accepted, a room only when every room of that name in the key is in one building', () => {
  const t = (title, outer, inner) => ({ title, places: [{ name: outer, outer: true }, { name: inner, outer: false, inner: outer }] });
  const ok = accepted([t('Timer', 'Eden Café', 'Cafe'), t('Board', 'Eden Café', 'Cafe'), t('Hearth', 'Workshop 3', 'Barn'), t('Press', 'Village Barn', 'Barn')]);
  assert.deepEqual(ok.map((p) => p.map((x) => x.name)), [['Eden Café', 'Cafe'], ['Eden Café', 'Cafe'], ['Workshop 3'], ['Village Barn']]);
});
