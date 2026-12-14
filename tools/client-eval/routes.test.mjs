import { test } from 'node:test';
import assert from 'node:assert/strict';
import { compare, failed, FIND_STEP, lookStep, findSays, inspectOccupants, markdown, nearOf, sameMetres, summary } from './routes.mjs';

const BENCH = 'w-5730', CUP = 'w-10649', BEA = 'b-2';
// Shapes as the pinned client (0.6.27) answers them on a local Eden.
const reading = ({ seat = BENCH, held = [], findDoing = `sitting on bench-2`, by = 'Bea', cupParent = BEA, cupName = 'cup', back = '0.7 m' } = {}) => ({
  observer: 'Ada',
  own: { ok: true, age: 700, room: { name: 'ground 1', kind: 'eden:ground' }, place: { name: 'fire-circle' }, seat: seat ? { id: seat, name: 'bench-2' } : undefined, holding: held.length ? held : 'nothing', souls_near: [`Ada (${back})`] },
  found: { ok: true, age: 900, found: [{ id: BEA, name: 'Bea', kind: 'souls:body', parent: seat ?? 'w-1', in: 'bench-2, fire-circle, lawn', metres: 1, doing: findDoing }] },
  obs: { ok: true, age: 800, souls_near: ['Bea (0.7 m)', 'Cal (21 m)'] },
  inspected: {
    [BENCH]: { ok: true, age: 600, parts: [{ id: `${BENCH}/left`, state: by ? 'taken' : 'free', by }, { id: `${BENCH}/right`, state: 'free' }] },
    [CUP]: { ok: true, age: 500, name: cupName, parent: cupParent },
  },
});
const key = (f) => `${f.fact} ${f.routes}`;
const off = (r) => compare('Bea', r).filter((f) => !f.agree).map(key);

test('nearOf and sameMetres: the distances `look` prints, within their rounding', () => {
  assert.deepEqual([...nearOf({ souls_near: ['Bea (0.7 m)', 'Cal (21 m)', 'odd line'] })], [['Bea', 0.7], ['Cal', 21]]);
  assert.ok(sameMetres(1, 0.7, FIND_STEP, lookStep), 'find\'s whole metre against look\'s tenth: 0.55 m');
  assert.ok(sameMetres(20, 21));
  assert.ok(!sameMetres(0.7, 1.3), 'two tenths: 0.15 m');
  assert.ok(!sameMetres(2, 2.3), 'look\'s "2 m" under 10 m is a tenth, not a whole metre');
  assert.ok(!sameMetres(21, 23));
});

test('findSays: the seat and held things in `find`\'s doing', () => {
  assert.deepEqual(findSays({ parent: BENCH, doing: 'sitting on bench-2' }), { seat: BENCH, seatName: 'bench-2', holding: [] });
  assert.deepEqual(findSays({ parent: 'w-853', doing: 'holding cup' }), { seat: null, seatName: null, holding: ['cup'] });
  assert.deepEqual(findSays({ parent: 'w-1' }), { seat: null, seatName: null, holding: [] });
});

test('inspectOccupants: parts taken by, and Souls among the related parts', () => {
  assert.deepEqual(inspectOccupants({ parts: [{ by: 'Bea' }, {}], related: { parts: { rows: [{ name: 'Bea', scale: 'soul' }, { name: 'leg', scale: 'thing' }] } } }), ['Bea']);
});

test('compare: every route agreeing; nothing against nothing is empty, not counted', () => {
  const facts = compare('Bea', reading());
  assert.deepEqual(facts.map(key), ['seat own~find', 'seat own~inspect', 'holding own~find', 'place own~find', 'metres find~look', 'between look~own']);
  assert.ok(facts.every((f) => f.agree), JSON.stringify(facts.filter((f) => !f.agree)));
  assert.deepEqual(facts.filter((f) => f.empty).map(key), ['holding own~find'], 'empty hands against empty hands');
  assert.equal(facts[1].on, BENCH, 'a fact about a thing names it');
  assert.equal(facts[0].age, 900, 'the oldest copy among the answers');
});

test('compare: a route that does not answer disagrees, never agrees by saying nothing', () => {
  assert.equal(failed({ hang: true }), 'hang');
  assert.equal(failed({ ok: false, code: 'daemon-down' }), 'daemon-down');
  assert.equal(failed({ ok: true }), null);
  const r = reading({ seat: null, findDoing: 'standing' });
  r.own = { ok: false, code: 'daemon-down' };
  assert.deepEqual(compare('Bea', r).map((f) => [key(f), f.agree]), [['read own', false]]);
  const h = reading();
  h.obs = { hang: true };
  assert.deepEqual(off(h), ['read look'], 'a hung look is a failed row, not a dropped distance');
  const i = reading();
  i.inspected[BENCH] = { ok: false, code: 'inspect.unknown-id' };
  assert.deepEqual(off(i), ['read inspect']);
});

test('compare: each disagreement is caught', () => {
  assert.deepEqual(off(reading({ by: null })), ['seat own~inspect'], 'the seat says nobody is in it');
  assert.deepEqual(off(reading({ findDoing: 'standing' })), ['seat own~find']);
  assert.deepEqual(off(reading({ back: '1.6 m' })), ['between look~own'], 'one Soul farther from the other than the other from it');
  const held = [{ id: CUP, name: 'cup' }];
  assert.deepEqual(off(reading({ held, findDoing: 'sitting on bench-2 and holding cup' })), []);
  assert.deepEqual(off(reading({ held, cupParent: 'w-8623', findDoing: 'sitting on bench-2 and holding cup' })), ['holding own~inspect']);
  assert.deepEqual(off(reading({ held })), ['holding own~find']);
  assert.deepEqual(off({ observer: 'Ada', own: { ok: true }, found: { ok: true, found: [] }, obs: { ok: true } }), ['found find']);
});

test('compare: a titled book (#8198) is known; another name difference is not', () => {
  const book = { id: CUP, name: 'The Breakfast Book', quoted: { title: 'The Breakfast Book' } };
  const titled = compare('Bea', reading({ held: [book], cupName: 'book 18', findDoing: 'sitting on bench-2 and holding book 18' }));
  assert.deepEqual(titled.filter((f) => !f.agree).map((f) => [key(f), f.known]), [['name own~inspect', '#8198'], ['holding own~find', '#8198']]);
  const apple = compare('Bea', reading({ held: [{ id: CUP, name: 'apple' }], cupName: 'cup', findDoing: 'sitting on bench-2 and holding cup' }));
  assert.deepEqual(apple.filter((f) => !f.agree).map((f) => [key(f), f.known]), [['name own~inspect', undefined], ['holding own~find', undefined]],
    'look says apple, inspect and find say cup: not a title, not filed');
  const untitled = compare('Bea', reading({ held: [{ ...book, quoted: { title: 'Another Book' } }], cupName: 'book 18', findDoing: 'sitting on bench-2 and holding book 18' }));
  assert.ok(untitled.filter((f) => !f.agree).every((f) => !f.known), 'a name that is not the quoted title is not filed');
  const other = compare('Bea', reading({ held: [{ id: CUP, name: 'cup' }], findDoing: 'sitting on bench-2 and holding mug' }));
  assert.deepEqual(other.filter((f) => !f.agree).map((f) => [key(f), f.known]), [['holding own~find', undefined]]);
});

test('compare: indoors the room is compared, outdoors the named place', () => {
  const r = reading();
  r.own.room = { name: 'Classroom', kind: 'eden:room' }; r.own.place = { name: 'meadow' }; r.found.found[0].in = 'chair-3, Classroom, school';
  assert.deepEqual(compare('Bea', r).filter((f) => /room|place/.test(f.fact)).map((f) => [key(f), f.agree]), [['room own~find', true]]);
  r.found.found[0].in = 'chair-3, Hall, school';
  assert.deepEqual(off(r), ['room own~find']);
  r.own.room = { name: 'Kitchen', kind: 'eden:room', in: 'floor 853, house-1' }; r.found.found[0].in = 'house-1, housing, meadow';
  r.own.place = { name: 'housing', in: 'meadow, east' };
  assert.deepEqual(compare('Bea', r).filter((f) => !f.agree).map((f) => [key(f), f.known]), [['room own~find', '#8203']], 'find names the building only');
  const wrong = reading();
  wrong.own.room = { name: 'Classroom', kind: 'eden:room', in: 'school' }; wrong.own.seat = { id: BENCH, name: 'chair-3' };
  wrong.found.found[0].in = 'chair-3, Hall, school';
  assert.deepEqual(compare('Bea', wrong).filter((f) => !f.agree).map((f) => [key(f), f.known]), [['room own~find', undefined]], 'another room is not the filed difference');
  const o = reading();
  o.found.found[0].in = 'bench-2, lawn';
  assert.deepEqual(off(o), ['place own~find']);
});

test('summary and markdown: the share over stated facts, settled, lasting and filed', () => {
  const rows = [
    { fact: 'seat', routes: 'own~find', agree: true },
    { fact: 'seat', routes: 'own~find', agree: true, empty: true },
    { fact: 'seat', routes: 'own~find', agree: false, lasting: false },
    { fact: 'between', routes: 'look~own', agree: false, lasting: true, soul: 'Bea', observer: 'Ada', said: [0.7, 1.6], age: 900 },
    { fact: 'name', routes: 'own~inspect', agree: false, lasting: true, known: '#8198', soul: 'Bea', observer: 'Ada', said: ['The Book', 'book 18'], age: 900 },
    { fact: 'between', routes: 'look~own', agree: true },
  ];
  const s = summary(rows);
  assert.deepEqual([s.facts, s.empty, s.agree, s.agreePct, s.settled, s.lasting, s.known, s.unknown, s.agreeAfterAgePct], [5, 1, 2, 40, 1, 2, 1, 1, 60]);
  assert.deepEqual(s.by['seat own~find'], { facts: 2, empty: 1, agree: 1, settled: 1, lasting: 0, known: 0 });
  const md = markdown(rows, s);
  assert.match(md, /\| \*\*all\*\* \| \| \*\*5\*\* \| \*\*2 \(40 %\)\*\* \| 1 \| \*\*2\*\* \| 1 \| 1 \|/);
  assert.match(md, /between look~own, Bea read by Ada: 0.7 against 1.6/);
  assert.match(md, /name own~inspect \(#8198\), Bea read by Ada/);
});
