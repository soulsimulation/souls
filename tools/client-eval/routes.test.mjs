import { test } from 'node:test';
import assert from 'node:assert/strict';
import { compare, findSays, inspectOccupants, markdown, nearOf, sameMetres, summary } from './routes.mjs';

const BENCH = 'w-5730', CUP = 'w-10649', BEA = 'b-2';
// Shapes as the pinned client (0.6.27) answers them on a local Eden.
const reading = ({ seat = BENCH, held = [], findDoing = `sitting on bench-2`, by = 'Bea', cupParent = BEA, back = '0.7 m' } = {}) => ({
  observer: 'Ada',
  own: { age: 700, room: { name: 'ground 1' }, place: { name: 'fire-circle' }, seat: seat ? { id: seat, name: 'bench-2' } : undefined, holding: held.length ? held : 'nothing', souls_near: [`Ada (${back})`] },
  found: { age: 900, found: [{ id: BEA, name: 'Bea', kind: 'souls:body', parent: seat ?? 'w-1', in: 'bench-2, fire-circle, lawn', metres: 1, doing: findDoing }] },
  obs: { age: 800, souls_near: ['Bea (0.7 m)', 'Cal (21 m)'] },
  inspected: {
    [BENCH]: { age: 600, parts: [{ id: `${BENCH}/left`, state: by ? 'taken' : 'free', by }, { id: `${BENCH}/right`, state: 'free' }] },
    [CUP]: { age: 500, name: 'cup', parent: cupParent },
  },
});

test('nearOf and sameMetres: the distances `look` prints', () => {
  assert.deepEqual([...nearOf({ souls_near: ['Bea (0.7 m)', 'Cal (21 m)', 'odd line'] })], [['Bea', 0.7], ['Cal', 21]]);
  assert.ok(sameMetres(0.7, 1));
  assert.ok(sameMetres(20, 21.5));
  assert.ok(!sameMetres(0.7, 1.4));
});

test('findSays: the seat and held things in `find`\'s doing', () => {
  assert.deepEqual(findSays({ parent: BENCH, doing: 'sitting on bench-2' }), { seat: BENCH, seatName: 'bench-2', holding: [] });
  assert.deepEqual(findSays({ parent: 'w-853', doing: 'holding cup' }), { seat: null, seatName: null, holding: ['cup'] });
  assert.deepEqual(findSays({ parent: 'w-1' }), { seat: null, seatName: null, holding: [] });
});

test('inspectOccupants: parts taken by, and Souls among the related parts', () => {
  assert.deepEqual(inspectOccupants({ parts: [{ by: 'Bea' }, {}], related: { parts: { rows: [{ name: 'Bea', scale: 'soul' }, { name: 'leg', scale: 'thing' }] } } }), ['Bea']);
});

test('compare: every route agreeing', () => {
  const facts = compare('Bea', reading());
  assert.deepEqual(facts.map((f) => `${f.fact} ${f.routes}`), ['seat own~find', 'seat own~inspect', 'holding own~find', 'place own~find', 'metres find~look', 'between look~own']);
  assert.ok(facts.every((f) => f.agree), JSON.stringify(facts.filter((f) => !f.agree)));
  assert.equal(facts[0].age, 900, 'the oldest copy among the answers');
});

test('compare: each disagreement is caught', () => {
  const off = (r) => compare('Bea', r).filter((f) => !f.agree).map((f) => `${f.fact} ${f.routes}`);
  assert.deepEqual(off(reading({ by: null })), ['seat own~inspect'], 'the seat says nobody is in it');
  assert.deepEqual(off(reading({ findDoing: 'standing' })), ['seat own~find']);
  assert.deepEqual(off(reading({ back: '1.6 m' })), ['between look~own'], 'one Soul farther from the other than the other from it');
  const held = [{ id: CUP, name: 'cup' }];
  assert.deepEqual(off(reading({ held, findDoing: 'sitting on bench-2 and holding cup' })), []);
  assert.deepEqual(off(reading({ held, cupParent: 'w-8623', findDoing: 'sitting on bench-2 and holding cup' })), ['holding own~inspect']);
  assert.deepEqual(off(reading({ held: [{ id: CUP, name: 'The Breakfast Book' }], findDoing: 'sitting on bench-2 and holding cup' })), ['holding own~find', 'name own~inspect'], 'a held thing called by its title in one route and its name in another');
  assert.deepEqual(off(reading({ held })), ['holding own~find']);
  const indoors = reading();
  indoors.own.room = { name: 'Classroom' }; indoors.own.place = { name: 'meadow' }; indoors.found.found[0].in = 'chair-3, Classroom, school';
  assert.deepEqual(off(indoors), [], 'find names the room, look the meadow the building stands in');
  indoors.found.found[0].in = 'chair-3, Hall, school';
  assert.deepEqual(off(indoors), ['place own~find']);
  assert.deepEqual(off({ observer: 'Ada', own: {}, found: { found: [] }, obs: {} }), ['found find']);
});

test('summary and markdown: the share, settled and lasting', () => {
  const rows = [
    { fact: 'seat', routes: 'own~find', agree: true },
    { fact: 'seat', routes: 'own~find', agree: false, lasting: false },
    { fact: 'between', routes: 'look~own', agree: false, lasting: true, soul: 'Bea', observer: 'Ada', said: [0.7, 1.6], age: 900 },
    { fact: 'between', routes: 'look~own', agree: true },
  ];
  const s = summary(rows);
  assert.deepEqual([s.facts, s.agree, s.agreePct, s.settled, s.lasting, s.agreeAfterAgePct], [4, 2, 50, 1, 1, 75]);
  assert.deepEqual(s.by['between look~own'], { facts: 2, agree: 1, settled: 0, lasting: 1 });
  const md = markdown(rows, s);
  assert.match(md, /\| \*\*all\*\* \| \| \*\*4\*\* \| \*\*2 \(50 %\)\*\* \| 1 \| \*\*1\*\* \|/);
  assert.match(md, /between look~own, Bea read by Ada: 0.7 against 1.6/);
});
