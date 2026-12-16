// A form's thing argument left out is chosen by its selector as worldd's `select_thing` chooses it (#3914).
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { selectThing } from './rules.ts';

const state = {
  actor: 'me',
  nodes: {
    room: { children: ['me', 'kit', 'a', 'b', 'c', 'other'] },
    me: { hands: {}, at_mm: [0, 0, 0] },
    other: { hands: {}, at_mm: [1, 0, 0] },
    kit: { kind: 'test:kit', at_mm: [5000, 0, 0] },
    a: { kind: 'test:x', at_mm: [300, 0, 0] },
    b: { kind: 'test:y', at_mm: [100, 0, 0] },
    c: { kind: 'test:x', at_mm: [900, 0, 0] },
  },
};
const sel = (o: Record<string, unknown>) => ({ of: 'things', in: 'here', anchor: 'me', order: 'nearest', rank: 1, ...o });

test('a thing selector: nearest, furthest, rank, last and kind; never a body or the act\'s node', () => {
  assert.equal(selectThing(sel({}), 'kit', state), 'b');
  assert.equal(selectThing(sel({ rank: 2 }), 'kit', state), 'a');
  assert.equal(selectThing(sel({ order: 'furthest' }), 'kit', state), 'c');
  assert.equal(selectThing(sel({ rank: 'last' }), 'kit', state), 'c');
  assert.equal(selectThing(sel({ kind: 'test:x' }), 'kit', state), 'a');
  assert.equal(selectThing(sel({ anchor: 'this', order: 'furthest' }), 'kit', state), 'b');
  assert.equal(selectThing(sel({ in: 'parent' }), 'kit', state), 'b');
  assert.equal(selectThing(sel({ kind: 'test:none' }), 'kit', state), null);
  assert.equal(selectThing(sel({ rank: 9 }), 'kit', state), null);
  assert.equal(selectThing(sel({ in: 'this' }), 'kit', state), null);
  assert.equal(selectThing({ of: 'free_slots' }, 'kit', state), undefined);
});

test('a thing selector here: what the actor holds counts, a thing past 20 m and a body by its link do not', () => {
  const st = {
    actor: 'me',
    nodes: {
      room: { children: ['me', 'kit', 'far', 'other'] },
      me: { hands: { right: 'held' }, at_mm: [0, 0, 0] },
      held: { kind: 'test:x', at_mm: [0, 0, 0] },
      far: { kind: 'test:x', at_mm: [25_000, 0, 0] },
      other: { kind: 'test:x', links: { 'souls:body-of': ['s'] }, at_mm: [1, 0, 0] },
      kit: { kind: 'test:kit', at_mm: [5000, 0, 0] },
    },
  };
  assert.equal(selectThing(sel({ kind: 'test:x' }), 'kit', st), 'held');
  assert.equal(selectThing(sel({ kind: 'test:x', order: 'furthest' }), 'kit', st), 'held', 'the far one is out of reach');
});


test('a thing selector held: only what the actor holds, of a kind or of one of a list (#7638)', () => {
  const st = {
    actor: 'me',
    nodes: {
      room: { children: ['me', 'kit', 'near'] },
      me: { hands: { left: 'cup', right: 'rag' }, at_mm: [0, 0, 0] },
      cup: { kind: 'test:cup', at_mm: [200, 0, 0] },
      rag: { kind: 'test:rag', at_mm: [100, 0, 0] },
      near: { kind: 'test:cup', at_mm: [50, 0, 0] },
      kit: { kind: 'test:kit', at_mm: [500, 0, 0] },
    },
  };
  assert.equal(selectThing(sel({ in: 'held' }), 'kit', st), 'rag');
  assert.equal(selectThing(sel({ in: 'held', kind: 'test:cup' }), 'kit', st), 'cup');
  assert.equal(selectThing(sel({ in: 'held', kind: ['test:bowl', 'test:cup'] }), 'kit', st), 'cup');
  assert.equal(selectThing(sel({ in: 'held', kind: 'test:bowl' }), 'kit', st), null);
  assert.equal(selectThing(sel({ kind: ['test:cup', 'test:kit'] }), 'kit', st), 'near');
});

test('#7395: a here set is never what the body stands on, and a thing in a slot finds the thing that holds it (as worldd)', () => {
  const st = {
    actor: 'me',
    nodes: {
      root: { children: ['ground'], at_mm: [0, 0, 0] },
      ground: { kind: 'test:ground', children: ['me', 'bench', 'stool'], at_mm: [0, 0, 0] },
      me: { hands: {}, at_mm: [0, 0, 0] },
      bench: { kind: 'test:dye_bench', children: ['cloth'], at_mm: [3000, 0, 0] },
      cloth: { kind: 'test:cloth', at_mm: [3000, 800, 0] },
      stool: { kind: 'test:stool', at_mm: [6000, 0, 0] },
    },
  };
  // the body's own sit-down spot, born at the ground's origin: the nearest thing, never the ground or the root at 0 mm
  assert.equal(selectThing(sel({}), 'me', st), 'bench');
  // a cloth in the bench's slot: its nearest thing here is that bench
  assert.equal(selectThing(sel({ anchor: 'this' }), 'cloth', st), 'bench');
});

test('a thing selector with has: only a thing whose entry declares the field, or whose fields carry it (#8585)', () => {
  const kinds = { 'test:jug': { kind: 'test:jug', state: { water: { n: 1, default: 0, audience: { rule: 'everyone' as const } } } }, 'test:x': { kind: 'test:x' } };
  // b (test:y) is nearest; a and c (test:x) declare nothing; only a fields-carrying node or a jug qualifies.
  assert.equal(selectThing(sel({ has: 'water' }), 'kit', state, kinds), null);
  const st = { ...state, nodes: { ...state.nodes, room: { children: [...state.nodes.room.children, 'j', 'w'] }, j: { kind: 'test:jug', at_mm: [700, 0, 0] }, w: { kind: 'test:x', fields: { water: 5 }, at_mm: [800, 0, 0] } } };
  assert.equal(selectThing(sel({ has: 'water' }), 'kit', st, kinds), 'j');
  assert.equal(selectThing(sel({ has: 'water', rank: 2 }), 'kit', st, kinds), 'w');
  assert.equal(selectThing(sel({ has: 'water', kind: 'test:x' }), 'kit', st, kinds), 'w');
  assert.equal(selectThing(sel({}), 'kit', st, kinds), 'b');
  assert.equal(selectThing(sel({ has: 7 }), 'kit', st, kinds), undefined);
});
