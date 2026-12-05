import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { postTalk, publicStimuli, takeDownTalk } from './stimuli.mjs';

test('addressed speech uses the other owner and matching public body, never the target client', async () => {
  const calls = [], journal = [];
  const target = { soul: 's_target', home: 'owner-one', info: () => ({ body: 'target-body' }) };
  const sender = { soul: 's_sender', home: 'owner-two', info: () => ({ body: 'sender-body' }), cli: async (...args) => { calls.push(args); return { ok: true }; } };
  const rows = [];
  const viewer = { said: () => rows, until: async predicate => { rows.push({ speaker: 'sender-body', words: 'Hello Alder' }); return predicate(viewer); } };
  const handle = publicStimuli({ seats: [target, null, null, null, null, sender], viewer, bindings: {} }, row => journal.push(row));
  assert.equal((await handle({ kind: 'address', from: 'b', to: 'a', text: 'Hello Alder', id: 'speech' })).applied, true);
  assert.deepEqual(calls, [['say', '--to', 'target-body', 'Hello Alder']]);
  assert.ok(journal.some(r => r.type === 'public-speech' && r.seen));
  sender.home = target.home;
  await assert.rejects(handle({ kind: 'address', from: 'b', to: 'a', text: 'bad' }), /other owner/);
});

test('calendar cancellation requires publicly posted before and publicly unposted after', async () => {
  let posted = true; const calls = [], snapshots = [];
  const viewer = { node: () => ({ kind: 'eden:calendar_entry@1' }), links: () => posted ? [{ type: 'eden:poster', end: 'poster' }] : [], played: 10,
    until: async predicate => predicate(viewer) };
  const poster = { soul: 's_poster', cli: async (...args) => { calls.push(args); if (args[0] === 'act') posted = false; return { ok: true, phase: 'done' }; } };
  assert.equal((await takeDownTalk({ viewer, poster, item: 'notice', journal: row => snapshots.push(row) })).applied, true);
  assert.deepEqual(calls[0], ['act', 'take_down:notice', '--wait']);
  assert.deepEqual(snapshots.filter(r => r.type === 'public-calendar').map(r => r.posted), [true, false]);
  await assert.rejects(takeDownTalk({ viewer, poster, item: 'notice', journal: () => {} }), /posted/);
  posted = true; poster.cli = async () => ({ ok: true, phase: 'done' });
  assert.equal((await takeDownTalk({ viewer, poster, item: 'notice', journal: () => {} })).applied, false, 'a done receipt cannot stand in for public cancellation');
});

test('talk readiness requires both a public poster and a matching live calendar row', async () => {
  let items = []; const calls = [], rows = [];
  const poster = { soul: 's_poster', cli: async (...args) => { calls.push(args); return args[1] === 'add' ? { ok: true, item: 'notice' } : { ok: true, items }; } };
  const viewer = { node: () => ({ kind: 'eden:calendar_entry@1' }), links: () => [{ type: 'eden:poster', end: 'poster' }], played: 20, until: async predicate => predicate(viewer) };
  const fixture = { seats: [null, null, null, null, null, poster], viewer, bindings: { hall: 'hall' } };
  await assert.rejects(postTalk({ fixture, journal: row => rows.push(row), inMinutes: 15 }), /absent/);
  items = [{ id: 'notice', title: 'talk (at hall)', phase: 'soon' }];
  assert.equal(await postTalk({ fixture, journal: row => rows.push(row), inMinutes: 15 }), 'notice');
  assert.deepEqual(calls[0], ['calendar', 'add', 'talk', '--place', 'hall', '--in', '15', '--for', '30']);
  assert.equal(rows.at(-1).calendar.id, 'notice');
});
