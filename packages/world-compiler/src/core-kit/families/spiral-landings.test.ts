// #8772: the spiral-landing building revisions are pinned; a change here is a new revision and a new supplement.
import test from 'node:test';
import assert from 'node:assert/strict';
import { coreLibrary } from '../../library.ts';
import { STAIR_GAP } from './spiral-landings.family.ts';

const PINNED: [string, string, string][] = [
  ['core/tower@3', 'core/tower@4', '29d350d0c991c4bf5386d1935c5a96ce6759cf7797b9d4263976f4c4d3eda829'],
  ['core/lighthouse@3', 'core/lighthouse@4', '05bdde4efdfbb75513d123449151f18ac65315ee3ce37c4703ceac7789efa0f2'],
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
