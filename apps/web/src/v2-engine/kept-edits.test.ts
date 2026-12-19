// #8862: the creator's own edits the world still keeps for undo, read from its answer, put into God Mode's public list in
// their place and named by an undo and a redo.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { closedWords, emptyWords, keptWords, readKept, toldWords, turnedBy, turnedNote, withKept, type KeptEdit } from './kept-edits.ts';
import type { Edit } from './edit-log.ts';
import type { BuildNode } from './creator-build.ts';

const scope = new Uint8Array(16).fill(0x1a), S = '1a'.repeat(16), ME = `${'c0'.repeat(16)}-1`, OTHER = `${'c1'.repeat(16)}-1`;
const id = (n: number) => [scope, n];
const thing = (did: number, n: number, kind: string, parent?: [number, string], closed = false) => new Map<number, unknown>([
  [1, did], [2, id(n)], [3, kind], ...(parent ? [[4, id(parent[0])], [5, parent[1]]] as [number, unknown][] : []), ...(closed ? [[6, 1]] as [number, unknown][] : [])]);
const edit = (first: number, at: number, state: number, things: unknown[], rest: [number, unknown][] = []) => new Map<number, unknown>([[1, first], [2, at], [3, state], [5, things], ...rest]);
const CHEST: [number, string] = [4, 'eden:chest'];

test('an answer\'s edits read as the world wrote them; one of a later world is left out, never the whole list', () => {
  const [a, b, ...rest] = readKept([
    edit(90, 1_000, 1, [thing(1, 7, 'eden:coffee_mug', CHEST, true)], [[4, 2_000], [6, 3]]),
    edit(80, 900, 0, [thing(3, 1, 'souls:place')]), edit(70, 800, 9, []), 'no edit']);
  assert.deepEqual(a, { first: 90, at: 1_000, state: 'undone', turned: 2_000, more: 3, things: [{ did: 'placed', node: `${S}.7`, kind: 'eden:coffee_mug', parent: `${S}.4`, parentKind: 'eden:chest', closed: true }] });
  assert.deepEqual([b!.state, b!.turned, b!.more, b!.things[0]!.parent, b!.things[0]!.closed], ['made', null, 0, null, false]);
  assert.deepEqual([rest, readKept(undefined)], [[], []]);
});

test('a thing the page\'s stream does not hold is named by its kind, one it holds as the stream shows it', () => {
  const nodes = new Map<string, BuildNode>([[`${S}.3`, { id: `${S}.3`, kind: 'souls:place', parent: `${S}.1`, placeName: 'the pond' }]]);
  const words = (things: unknown[], more = 0) => keptWords(readKept([edit(1, 1, 0, things, more ? [[6, more]] : [])])[0]!, nodes);
  assert.equal(words([thing(1, 7, 'eden:coffee_mug', CHEST, true)]), 'placed the coffee mug in the chest');
  assert.equal(words([thing(2, 7, 'eden:coffee_mug', CHEST, true)]), 'moved the coffee mug to the chest');
  assert.equal(words([thing(4, 7, 'eden:coffee_mug', CHEST, true)]), 'removed the coffee mug from the chest');
  assert.equal(words([thing(1, 8, 'eden:park_bench', [3, 'souls:place'])]), 'placed the park bench in the pond');
  assert.equal(words([thing(1, 8, 'eden:wall', [2, 'eden:ground']), thing(1, 9, 'eden:wall', [2, 'eden:ground']), thing(3, 3, 'souls:place')]),
    'placed the wall (2) on the ground; changed the pond');
  const five = ['a', 'b', 'c', 'd', 'e'].map((k, n) => thing(1, 10 + n, `eden:${k}`, [2, 'eden:ground']));
  assert.equal(words(five, 4), 'placed the a, the b, the c and 6 more on the ground');
});

const kept = (first: number, at: number, state: KeptEdit['state'], turned: number | null, closed: boolean): KeptEdit =>
  ({ first, at, state, turned, more: 0, things: [{ did: 'placed', node: `${S}.7`, kind: 'eden:coffee_mug', parent: `${S}.4`, parentKind: 'eden:chest', closed }] });

test('the list holds each edit once, in order: hidden ones by their time, public ones by name, an earlier page\'s in its turn', () => {
  const pub = (at: number, creator: string, kind: Edit['rows'][number]['kind']): Edit => ({ at, creator, rows: [{ kind, node: `${S}.2` }] });
  const list = [pub(500, ME, 'souls:undone'), pub(400, OTHER, 'souls:placed'), pub(300, ME, 'souls:placed')];
  const own = [kept(50, 350, 'undone', 500, false), kept(40, 450, 'redone', 480, true), kept(30, 400, 'made', null, true), kept(20, 300, 'made', null, false), kept(10, 100, 'made', null, true)];
  const shown = withKept(list, own, ME, null).map((e) => [e.at, e.creator === ME, e.told ? toldWords(e.told, null) : null]);
  const placed = 'laced the coffee mug in the chest';
  assert.deepEqual(shown, [
    [500, true, `Undid: p${placed}`], [480, true, `Redid: p${placed}`], [450, true, `P${placed}`],
    [400, true, `P${placed}`], [400, false, null], [350, true, `P${placed}`], [300, true, `P${placed}`], [100, true, `P${placed}`],
  ]);
  assert.deepEqual(withKept(list, own, ME, 300).map((e) => e.at), [500, 480, 450, 400, 400, 350, 300], 'the one of 100 waits for the earlier page');
  assert.deepEqual(withKept(list, [], ME, null), list, 'a world that keeps nothing (a restart) leaves the public list');
});

test('an undo is named by the newest edit undone before its receipt, never by one its agent undid after', () => {
  const own = [kept(90, 1, 'undone', 9, false), kept(70, 2, 'undone', 7, true), kept(60, 3, 'redone', 6, false), kept(50, 4, 'made', null, false)];
  assert.equal(turnedBy(own, 'undo', 72)!.first, 70);
  assert.equal(turnedBy(own, 'undo', 95)!.first, 90);
  assert.equal(turnedBy(own, 'redo', 95)!.first, 60);
  assert.equal(turnedBy(own, 'undo', 70), null);
  assert.equal(turnedNote(own[1]!, 'undo', null), 'Undid: placed the coffee mug in the chest (inside a closed container).');
  assert.equal(turnedNote(own[2]!, 'redo', null), 'Redid: placed the coffee mug in the chest.');
});

test('a world that does not tell its kept edits: the list never claims to show every edit, and says Undo may take back another', () => {
  for (const words of [emptyWords(false), closedWords(false)]) {
    assert.match(words, /closed container/);
    assert.match(words, /Undo may take back one/);
  }
  assert.doesNotMatch(emptyWords(true), /not those/);
  assert.match(closedWords(true), /listed only to you/);
});
