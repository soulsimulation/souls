import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { timelinePlan, runTimeline } from './controller.mjs';

const scene = { id: 'example', durationSeconds: 10, timeline: [{ at: 0, kind: 'owner-away' }, { at: 3, kind: 'address', text: 'Hello' }, { at: 7, kind: 'calendar-cancel' }] };

test('interventions use initial owner ask time and exact comparison arm', () => {
  assert.deepEqual(timelinePlan(scene, 1000).map(e => e.scheduledAt), [4000, 8000]);
  assert.throws(() => timelinePlan(scene, NaN));
  assert.throws(() => timelinePlan({ ...scene, arms: ['direct-act', 'wake-review'] }, 1000));
  assert.equal(timelinePlan({ ...scene, arms: ['direct-act', 'wake-review'] }, 1000, 'wake-review')[0].arm, 'wake-review');
  assert.throws(() => timelinePlan({ ...scene, timeline: [{ at: -1, kind: 'address' }] }, 1000));
});

test('a fake clock applies each intervention once, records timing, and does not claim behavioral proof', async () => {
  let now = 1000; const events = [], rows = [], waits = [];
  const result = await runTimeline({ scene, startedAt: now, now: () => now, waitUntil: async at => { waits.push(at); now = at; }, journal: row => rows.push(row),
    handle: async event => { events.push(event); return { applied: true, evidence: ['commands.jsonl#one'] }; } });
  assert.deepEqual(waits, [4000, 8000, 11000]);
  assert.equal(events.length, 2);
  assert.ok(rows.filter(r => r.type === 'intervention-result').every(r => r.status === 'RECORDED' && r.latenessMs === 0));
  assert.equal(result.completed, true); assert.equal(result.behavioralScores, 'UNKNOWN');
});

test('missing adapters, missing evidence, late interventions and runtime failures remain unknown', async () => {
  for (const handle of [async () => ({ applied: false, reason: 'unsupported' }), async () => ({ applied: true }), async () => { throw Error('transport failed'); }]) {
    let now = 1000;
    const result = await runTimeline({ scene, startedAt: now, now: () => now, waitUntil: async at => { now = at; }, handle });
    assert.equal(result.completed, false); assert.ok(result.events.every(e => e.status === 'UNKNOWN'));
  }
  let calls = 0;
  const late = await runTimeline({ scene, startedAt: 1000, now: () => 100000, waitUntil: async () => {}, handle: async () => { calls++; } });
  assert.equal(calls, 0); assert.ok(late.events.every(e => e.status === 'UNKNOWN'));
});

test('aborting a timeline never delivers later stimuli', async () => {
  const controller = new AbortController(); let calls = 0;
  await assert.rejects(runTimeline({ scene, startedAt: 1000, signal: controller.signal,
    waitUntil: async () => controller.abort(Error('cancelled')), handle: async () => { calls++; } }), /cancelled/);
  assert.equal(calls, 0);
});
