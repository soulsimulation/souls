// A page left open on a busy world: the bridge kept the key of every line ever said (`saidSeen`), to say each once if a
// part came again, for as long as the page was open. It now keeps only the last minute of them (SAID_KEEP_US, the same
// horizon as the public lines it holds): a part played again within it still adds nothing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { V2Bridge } from './bridge.ts';

const Q = 2 ** 30, T0 = 1_000_000_000_000, PERIOD = 500_000, HOUR_PARTS = 7200;
const world = { id: 'w.0', kind: 'souls:place@1', parent: null, slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0], at: null };
const body = (id: string, soul: string, name: string) => ({ id, kind: 'souls:body@1', parent: 'w.0', slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0], at: T0, soul, name });
const lines = (n: number) => [
  { speaker: 'b.1', at: T0 + n * PERIOD, length: 1_000_000, reach: 10, ref: `r${n}`, words: `line ${n}` },
  { speaker: 'b.2', at: T0 + n * PERIOD + 1, length: 0, reach: 0, ref: 'private:c1', words: null, private: { conversation: 'c1', members: ['b.1', 'b.2'] } },
];
const part = (n: number) => ({ t: 'part' as const, p: { number: n, from: T0 + n * PERIOD, to: T0 + (n + 1) * PERIOD, nodes: [], removed: [], samples: [], said: lines(n) } as never });

test('an hour of said lines: the bridge keeps the last minute of their keys, and a part played again still adds nothing', () => {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, body('b.1', 'soul-abc-1', 'Ada'), body('b.2', 'soul-abc-2', 'Bo')], removed: [] } as never });
  for (let n = 0; n < HOUR_PARTS; n++) b.receive(part(n));
  const inside = b as unknown as { saidSeen: { size: number }; pendingSaid: unknown[] };
  // a minute of parts is 120, two lines each; all kept would be 14,400
  assert.ok(inside.saidSeen.size <= 2 * 121, `the keys of the last minute only (${inside.saidSeen.size})`);
  const talking = () => b.view.conversations.filter((m) => m.kind === 'conversation.talking').length;
  const [turns, pending] = [talking(), inside.pendingSaid.length];
  b.receive(part(HOUR_PARTS - 1)); // the newest part again
  assert.equal(talking(), turns, 'its private turn is not shown twice');
  assert.equal(inside.pendingSaid.length, pending, 'its public line is not said twice');
});
