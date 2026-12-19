// #8772: the stair-turn building revision is pinned; a change here is a new revision.
import test from 'node:test';
import assert from 'node:assert/strict';
import { coreLibrary } from '../../library.ts';
import { STAIR_TURN } from './stair-turn.family.ts';

const PINNED: [string, string, string][] = [
  ['core/cottage@3', 'core/cottage@4', 'cb30ab5fadfe31c771dd4a3a9ff6c9e5189ba641d70df55d4c443d055c5d30cc'],
];
type Made = { make: { args: Record<string, unknown> } };
const bare = (d: unknown) => { const { stairTurn: _, ...args } = (d as Made).make.args; return JSON.stringify({ ...(d as object), version: 0, ref: 0, hash: 0, description: 0, make: { ...(d as Made).make, args } }); };

test('stair-turn revisions: pinned bytes, the line turns clear of the wall, nothing else changed', () => {
  const library = coreLibrary();
  for (const [from, ref, hash] of PINNED) {
    const old = library.get(from)!, d = library.get(ref)!;
    assert.equal(d.hash, hash, `${ref} keeps its bytes`);
    assert.equal((d as unknown as Made).make.args.stairTurn, STAIR_TURN);
    assert.equal((old as unknown as Made).make.args.stairTurn, undefined, `${from} has none`);
    assert.equal(bare(d), bare(old), `${ref} is ${from} apart from the turn`);
  }
});
