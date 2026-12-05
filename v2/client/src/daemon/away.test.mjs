import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { Wakes } from '../wake/wake.mjs';
import { Away } from './away.mjs';

function fixture(saved = {}, mode = { enabled: true, generation: 'g1' }) {
  const state = structuredClone(saved), wakes = new Wakes('me', { saved: state.wake });
  let barrier = mode, writes = 0;
  const a = new Away({ state, wakes, save: () => writes++, barrier: () => barrier, mail: () => [], now: () => 1000 });
  return { a, state, wakes, writes: () => writes, off: () => { barrier = { enabled: false, generation: 'g2' }; } };
}
const queued = f => f.wakes.merge([{ rule: 's1', why: 'meet for dinner', count: 1, at: 900 }]);
const claim = (f, ids) => f.a.op({ do: 'claim', generation: 'g1', turnId: 't1', wakeIds: ids });

test('snapshot is nonconsuming; claim persists and charges once, including after restart', () => {
  const f = fixture(); queued(f);
  const p = f.a.op({ do: 'snapshot' }).pending;
  assert.equal(p.length, 1); assert.equal(f.wakes.delivered.length, 0);
  assert.equal(claim(f, p.map(x => x.wakeId)).ok, true);
  assert.equal(claim(f, p.map(x => x.wakeId)).ok, true);
  assert.equal(f.wakes.delivered.length, 1); assert.ok(f.writes() > 0);
  const g = fixture(f.state);
  assert.equal(claim(g, p.map(x => x.wakeId)).ok, true);
  assert.equal(g.wakes.delivered.length, 1);
});

test('partial confirmation and release retain unhandled work and later arrivals', () => {
  const f = fixture(); queued(f);
  const id = f.a.op({ do: 'snapshot' }).pending[0].wakeId; claim(f, [id]);
  queued(f);
  assert.equal(f.a.op({ do: 'confirm', generation: 'g1', turnId: 't1', wakeIds: [id] }).ok, true);
  f.a.op({ do: 'release', generation: 'g1', turnId: 't1' });
  const pending = f.a.op({ do: 'snapshot' }).pending;
  assert.equal(pending.length, 1); assert.notEqual(pending[0].wakeId, id);
});

test('presence revokes a turn; the durable off barrier is consulted without mode IPC', () => {
  const f = fixture(); queued(f);
  claim(f, f.a.op({ do: 'snapshot' }).pending.map(x => x.wakeId));
  assert.equal(f.a.authorize({ turnId: 't1', generation: 'g1' }), true);
  f.a.presence({ do: 'claim', sessionId: 'owner' });
  assert.throws(() => f.a.authorize({ turnId: 't1', generation: 'g1' }), { code: 'away-owner-present' });
  f.a.presence({ do: 'release', sessionId: 'owner' });
  assert.throws(() => f.a.authorize({ turnId: 't1', generation: 'g1' }), { code: 'away-claim-missing' });
  f.off();
  assert.equal(f.a.authorize(null, true), true, 'off stops unattended turns, not the owner\'s reflexes or scheduled acts');
  assert.equal(f.a.authorize(null), true, 'direct owner commands remain available');
});

test('confirmed, released and cancelled outcomes are explicit; action evidence must belong to the turn', () => {
  const f = fixture(); queued(f);
  const wakeId = f.a.snapshot().pending[0].wakeId; claim(f, [wakeId]);
  assert.throws(() => f.a.op({ do: 'confirm', generation: 'g1', turnId: 't1', wakeIds: [wakeId], receipt: 9 }), { code: 'away-receipt-not-owned' });
  f.a.sent({ turnId: 't1', generation: 'g1' }, 9, ['walk']);
  f.a.received(9, { phase: 'accepted' });
  f.a.op({ do: 'confirm', generation: 'g1', turnId: 't1', wakeIds: [wakeId], receipt: 9 });
  assert.equal(f.a.snapshot().outcomes[0].receipt.phase, 'accepted');
  f.a.received(9, { phase: 'done' });
  assert.equal(f.a.snapshot().outcomes[0].receipt.phase, 'done');
  f.a.op({ do: 'release', generation: 'g1', turnId: 't1' }); queued(f);
  const next = f.a.snapshot().pending[0].wakeId;
  f.a.op({ do: 'claim', generation: 'g1', turnId: 't2', wakeIds: [next] });
  f.a.cancel('s1', 'cancelled by owner');
  assert.equal(f.a.snapshot().pending.length, 0);
  assert.equal(f.a.snapshot().outcomes.at(-1).event, 'cancelled');
  assert.throws(() => f.a.authorize({ turnId: 't2', generation: 'g1' }), { code: 'away-claim-missing' });
});

test('kept inbox is durable with its people wake; handled replay stays gone while later arrivals stay queued', async () => {
  const { KeptInbox } = await import('./inbox.mjs');
  const state = {}, wakes = new Wakes('me'); let saved;
  const save = () => { state.wake = wakes.snapshot(); saved = structuredClone(state); };
  const inbox = new KeptInbox({ state, save, now: () => 5000, wake: inboxIds => wakes.merge([{ rule: 'kept-inbox', why: 'words', at: 1000, count: 1, inboxIds, priority: 'people' }]) });
  const barrier = () => ({ enabled: true, generation: 'g1', delivered: [1000] });
  const a = new Away({ state, wakes, save, inbox, barrier, mail: () => [], now: () => 5000 });
  const frame = id => ({ version: 1, items: [{ id, speaker: 'Ada', kind: 'whisper', words: 'old words', saidAt: 1000, untrusted: true }], losses: { overflow: 0, expired: 0 }, lossId: 'zero', coverage: { complete: false } });
  inbox.receive(frame('one'), () => { assert.equal(saved.wake.queue[0].inboxIds[0], 'one'); });
  const id = a.snapshot().pending[0].wakeId;
  a.op({ do: 'claim', generation: 'g1', turnId: 't', wakeIds: [id] });
  const b = a.brief({ generation: 'g1', turnId: 't' });
  assert.equal(b.inbox.items[0].ageMs, 4000); assert.equal(b.inbox.items[0].untrusted, true);
  assert.equal(b.budget.hourLeft, 3); assert.equal(b.ownerBudget.hourLeft, 3);
  inbox.receive(frame('two'), () => {});
  a.op({ do: 'confirm', generation: 'g1', turnId: 't', wakeIds: [id] });
  inbox.receive(frame('one'), () => {});
  assert.deepEqual(inbox.view().items.map(i => i.id), ['two']);
  assert.deepEqual(saved.inbox.items.map(i => i.id), ['two']);
  assert.equal(a.snapshot().pending.length, 1);
});

test('owner off releases a persisted claim before delivering; with away off the owner reader is charged as without away', () => {
  const f = fixture(); queued(f);
  claim(f, f.a.snapshot().pending.map(w => w.wakeId));
  f.off();
  assert.equal(f.a.ownerWakes().length, 1);
  assert.equal(f.wakes.delivered.length, 2, 'handed again is charged again, as any re-handed wake');
  f.a.ownerConfirm();
  assert.equal(f.wakes.held.length, 0);
});

test('owner presence and away off stop only unattended turns: reflexes and scheduled acts run in every mode', () => {
  // The last mode is what the daemon's barrier reads from an unreadable away file.
  for (const mode of [null, { enabled: true, generation: 'g1' }, { enabled: false, generation: 'g1' }, { enabled: false, generation: null }]) {
    const f = fixture({}, mode);
    f.a.presence({ do: 'claim', sessionId: 'owner' });
    assert.equal(f.a.present(), true);
    assert.equal(f.a.authorize(null, true), true, `automatic sends run with presence held, mode ${JSON.stringify(mode)}`);
    assert.equal(f.a.authorize(null), true, 'direct owner commands run');
  }
  const viaOp = fixture({}, null);
  viaOp.a.op({ do: 'mode', enabled: false, generation: 'g1' });
  assert.equal(viaOp.a.authorize(null, true), true, 'off through the mode operation keeps automatic sends');
  const f = fixture(); queued(f);
  claim(f, f.a.snapshot().pending.map(w => w.wakeId));
  f.a.presence({ do: 'claim', sessionId: 'owner' });
  assert.throws(() => f.a.authorize({ turnId: 't1', generation: 'g1' }), { code: 'away-owner-present' });
  assert.throws(() => f.a.op({ do: 'claim', generation: 'g1', turnId: 't2', wakeIds: [] }), { code: 'away-owner-present' });
});

test('K29: an owner reader is charged whether or not away is on; with an owner message open it is free', () => {
  for (const mode of [null, { enabled: true, generation: 'g1' }]) {
    const f = fixture({}, mode); queued(f);
    f.a.presence({ do: 'claim', sessionId: 'owner' });
    assert.equal(f.a.ownerWakes().length, 1);
    assert.equal(f.wakes.delivered.length, 1, `mode ${JSON.stringify(mode)}`);
  }
  const state = {}, wakes = new Wakes('me', {});
  const a = new Away({ state, wakes, save: () => {}, barrier: () => null, mail: () => [{ id: 'm1', text: 'hi', at: 1 }], now: () => 1000 });
  wakes.merge([{ rule: 's1', why: 'meet for dinner', count: 1, at: 900 }]);
  assert.equal(a.ownerWakes().length, 1);
  assert.equal(wakes.delivered.length, 0, 'a delivery while an owner message is open is free');
});
