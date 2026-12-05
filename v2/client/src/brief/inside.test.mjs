// K16 (#6066): things inside a named place know it, and `look` shows named places. A copy built from records as a
// world sends them (CBOR, public names and words beside them) and read by `rowsOf`: a hall turned a quarter round on
// the open ground with two storeys, a screen upstairs and a chair below it; K14's named places beside it under the
// ground (a cinema and a stage upstairs, a lobby below, all three naming the hall), a campus and a pond with no
// building. Every answer is read from the rows, as `find` and `look` read them in the daemon.
import { strict as assert } from 'node:assert';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { encode } from '../history/day.mjs';
import { find } from '../find/find.mjs';
import { brief } from './brief.mjs';
import { rememberPublicNames, rememberPublicWords, rowsOf } from './copy.mjs';
import { insideOf } from './inside.mjs';

const SCOPE = Buffer.from('e0'.repeat(16), 'hex'), ONE = 2 ** 30;
const idOf = (n) => `${'e0'.repeat(16)}-${n}`;
const digest = (b) => createHash('sha256').update(b).digest();
const QUARTER = [Math.round(Math.SQRT1_2 * ONE), 0, Math.round(Math.SQRT1_2 * ONE), 0];
const rect = (x0, z0, x1, z1) => [[x0, z0], [x1, z0], [x1, z1], [x0, z1]].map(([x, z]) => [x * 1000, z * 1000]);

/** The world as records, with the body at `body` (m, in its floor's frame) and the cinema over `cinema` (m). */
function world({ body = [2, 0, 6], cinema = [101, 45, 109, 51] } = {}) {
  const all = new Map(), names = [], words = [];
  let n = 0;
  const node = (kind, { name, aliases, pos, rot, fields = new Map(), kids = [] } = {}, parent = null) => {
    const id = ++n;
    const made = kids.map((k) => k(id));
    if (name !== undefined) { const ref = digest(Buffer.from(name)); fields.set(4, ref); names.push([ref, name]); }
    if (aliases) { const w = ++n; fields.set(101, new Map([[21, [SCOPE, w]]])); words.push([[SCOPE, w], aliases.join('\n')]); }
    const m = new Map([[1, [SCOPE, id]], [2, kind], [5, new Map([[1, 1]])], [6, fields], [10, made.map((h) => Buffer.from(h, 'hex'))]]);
    if (parent !== null) m.set(3, [SCOPE, parent]);
    if (pos) m.set(7, new Map([[2, pos.map((v) => Math.round(v * 1e6))], [3, rot ?? [ONE, 0, 0, 0]]]));
    const raw = encode(m), hash = `1220${digest(raw).toString('hex')}`;
    all.set(hash, raw);
    return hash;
  };
  const kid = (kind, o) => (parent) => node(kind, o, parent);
  const place = (name, ring, within, aliases) => kid('eden:place', { name, aliases, fields: new Map([[11, ring], ...(within ? [[107, within]] : [])]) });
  // The hall is node 3: the world 1, the ground 2, then the hall's own (a node's id is given before its children's).
  const hall = [SCOPE, 3];
  const root = node('eden:world', {
    kids: [kid('eden:ground', {
      kids: [
        kid('eden:building', { name: 'Hall', pos: [100, 0, 50], rot: QUARTER, kids: [
          kid('eden:floor', { fields: new Map([[5, 1]]), kids: [kid('eden:screen', { name: 'Screen', pos: [2, 0, 3] }), kid('souls:body', { name: 'Ada', pos: body })] }),
          kid('eden:floor', { fields: new Map([[5, 0]]), kids: [kid('eden:chair', { name: 'Chair', pos: [2, 0, 3] })] }),
        ] }),
        place('Cinema', rect(...cinema), [hall, 1], ['picture house']),
        place('Stage', rect(105, 46, 108, 50), [hall, 1]),
        place('Lobby', rect(101, 45, 109, 51), [hall, 0]),
        place('Campus', rect(0, 0, 200, 200)),
        place('Pond', rect(120, 40, 130, 56)),
      ],
    })],
  });
  const copy = { roots: () => JSON.stringify({ 0: root }), record: (h) => all.get(h) };
  const raws = [...all.values()];
  rememberPublicNames(copy, encode(new Map([[22, raws], [26, names.map(([ref, name]) => [ref, Buffer.from(name)])]])));
  rememberPublicWords(copy, encode(new Map([[22, raws], [27, words.map(([id, w]) => [id, Buffer.from(w)])]])));
  return copy;
}
const byName = (rows, name) => [...rows.values()].find((r) => r.name === name);
const heldNames = (rows, name) => insideOf(rows).of(byName(rows, name).id).map((g) => g.row.name);

test('A1: a row inside a named place\'s outline, under its building and on its storey, carries it, nearest first', () => {
  const rows = rowsOf(world());
  assert.deepEqual(byName(rows, 'Cinema').within, { in: idOf(3), level: 1 }, 'field 107 read as the building and storey');
  // The screen at (2, 3) on the hall's upper floor is at (103, 48) in the world's frame: the hall is turned a quarter.
  assert.deepEqual(heldNames(rows, 'Screen'), ['Cinema', 'Campus']);
  // The body, at (106, 48), is in the stage too, the smaller place first; then the cinema, then the campus outside every building.
  assert.deepEqual(heldNames(rows, 'Ada'), ['Stage', 'Cinema', 'Campus']);
  // The chair below the screen is on the hall's ground floor: the lobby holds it, the cinema upstairs does not.
  assert.deepEqual(heldNames(rows, 'Chair'), ['Lobby', 'Campus']);
  // A place is held by a larger one around it, never by itself or a smaller one; the hall itself by none of its own.
  assert.deepEqual(heldNames(rows, 'Stage'), ['Cinema', 'Campus']);
  assert.deepEqual(heldNames(rows, 'Hall'), ['Campus']);
});

test('A1: it follows the thing as it moves and the place as it changes', () => {
  const moved = rowsOf(world({ body: [2, 0, -20] }));
  assert.deepEqual(heldNames(moved, 'Ada'), ['Campus'], 'walked out of the hall: (80, 48) in the world');
  const reshaped = rowsOf(world({ cinema: [104, 45, 109, 51] }));
  assert.deepEqual(heldNames(reshaped, 'Screen'), ['Campus'], 'the cinema reshaped past the screen');
  assert.deepEqual(heldNames(rowsOf(world()), 'Ada'), ['Stage', 'Cinema', 'Campus'], 'and back, from what was kept');
});

test('A3: find "screen in the cinema" finds the screen, and says where it is; a named place is where its building is', () => {
  const rows = rowsOf(world());
  const f = find(rows, 'screen in the cinema');
  assert.equal(f.found[0]?.name, 'Screen');
  assert.equal(f.found[0].in, 'Cinema, Hall, Campus');
  assert.deepEqual(f.found[0].why, ['name: screen', 'in: Cinema'], 'K09a\'s why names the place');
  assert.deepEqual(find(rows, '', { in: 'cinema' }).found.map((r) => r.name).sort(), ['Ada', 'Screen', 'Stage'], '--in a named place lists what it holds');
  assert.equal(find(rows, 'screen in the picture house').found[0]?.name, 'Screen', 'by an alias of the place');
  assert.equal(find(rows, 'chair in the cinema').found.length, 0, 'the chair is downstairs');
  // K14's report: a place inside a building showed as on the ground; it is in its building now.
  assert.equal(find(rows, 'cinema').found[0].in, 'Hall, Campus');
  assert.equal(find([...rows.values()], 'screen').found[0].name, 'Screen', 'a list of rows is searched as before');
});

test('A2: look says which named place the Soul is in, and lists the named places around it', () => {
  const rows = rowsOf(world()), me = byName(rows, 'Ada').id;
  const b = brief(rows, { me });
  assert.deepEqual(b.place, { name: 'Stage', id: byName(rows, 'Stage').id, in: 'Cinema, Campus' });
  const named = b.outward.filter((c) => c.kind === 'eden:place');
  // The pond is 14 m east of the body; the lobby is on the other storey of the hall the body stands in.
  assert.deepEqual(named, [{ name: 'Pond', kind: 'eden:place', id: byName(rows, 'Pond').id, away: '14 m' }]);
  const out = brief(rowsOf(world({ body: [2, 0, -20] })), { me });
  assert.deepEqual(out.place, { name: 'Campus', id: byName(rows, 'Campus').id });
  assert.deepEqual(out.outward.filter((c) => c.kind === 'eden:place').map((c) => `${c.name} ${c.away}`), ['Cinema 21 m', 'Stage 25 m', 'Pond 40 m']);
});
