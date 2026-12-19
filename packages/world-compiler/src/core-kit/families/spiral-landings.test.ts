// #8772: the spiral-landing building revisions are pinned; a change here is a new revision and a new supplement.
import test from 'node:test';
import assert from 'node:assert/strict';
import { coreLibrary } from '../../library.ts';
import { STAIR_GAP } from './spiral-landings.family.ts';

const PINNED: [string, string, string][] = [
  ['core/tower@3', 'core/tower@4', 'HASH core/tower@4'],
  ['core/lighthouse@3', 'core/lighthouse@4', 'HASH core/lighthouse@4'],
];
type Made = { make: { args: Record<string, unknown> } };
const bare = (d: unknown) => { const { stairGap: _, ...args } = (d as Made).make.args; return JSON.stringify({ ...(d as object), version: 0, ref: 0, hash: 0, description: 0, make: { ...(d as Made).make, args } }); };

test('spiral-landing revisions: pinned bytes, a gap between flights, nothing else changed', () => {
  const library = coreLibrary();
  for (const [from, ref, hash] of PINNED) {
    const old = library.get(from)!, d = library.get(ref)!;
    assert.equal(d.hash, hash, `${ref} keeps its bytes`);
    assert.equal((d as unknown as Made).make.args.stairGap, STAIR_GAP);
    assert.equal((old as unknown as Made).make.args.stairGap, undefined, `${from} has none`);
    assert.equal(bare(d), bare(old), `${ref} is ${from} apart from the gap`);
  }
});
