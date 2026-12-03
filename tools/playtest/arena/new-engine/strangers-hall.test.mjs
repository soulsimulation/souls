// The full hall (#5709): its template, its cast and its seat's reading of `look`. No world is started.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CAST, DISCONNECTS, HALL_BODIES, HALL_PATH, castArgs, hallTemplate } from './strangers-hall.mjs';
import { stepOf, talkOf, wear } from './strangers-hall-seat.mjs';
import { chosen } from './strangers.mjs';

const talk = 'ab'.repeat(16) + '-40';

test('#5709: a seat takes its part\'s command from the talk line, or makes it from the line\'s id when none is offered', () => {
  const free = `the hall lecture (${talk}, 4.1 m) has free places: speaker, listener (3). Joining walks you to your place and you stay until you send \`leave ${talk}\`: \`join ${talk} speaker\` or \`join ${talk}\``;
  assert.deepEqual(talkOf({ to_join: [free] }, 'speaker'), { id: talk, command: `join ${talk} speaker`, offered: true });
  assert.deepEqual(talkOf({ to_join: [free] }, 'listener'), { id: talk, command: `join ${talk}`, offered: true });
  const held = `the hall lecture (${talk}, 4.1 m, speaker Ada) has free places: listener (2). Joining walks you to your place and you stay until you send \`leave ${talk}\`: \`join ${talk}\``;
  assert.deepEqual(talkOf({ to_join: [held] }, 'speaker'), { id: talk, command: `join ${talk} speaker`, offered: false });
  const full = `the hall lecture (${talk}, 4.1 m, speaker Ada) has no free place`;
  assert.deepEqual(talkOf({ to_join: [full] }, 'listener'), { id: talk, command: `join ${talk}`, offered: false });
  assert.equal(talkOf({ to_join: ['a crew (x) wants a back: `carry grip x back`'] }, 'listener'), null);
  assert.equal(talkOf({}, 'listener'), null);
  assert.equal(stepOf({ ok: false, code: 'seats-full', detail: `are full; free: none; a place frees when its holder leaves: \`wait\`, then \`join ${talk}\`` }), 'wait');
  assert.equal(stepOf({ ok: false, code: 'seats-full', detail: 'are full' }), null);
});

test('#5709: six benches face the speaker\'s place; the cast fills them, refuses two late arrivals, and leaves', () => {
  const lectern = { op: 'place', def: 'core/hall_lecture@1', name: 'hall-lecture', p: [0, 0, 4], r: Math.PI };
  const t = hallTemplate({ name: 'Hall', batches: [{ group: 'hall', ops: [lectern, { op: 'place', def: 'core/bench@1', name: 'bench-1', p: [-1.4, 0, 0], r: 0.33 }] }] });
  const benches = t.batches[0].ops.filter((o) => o.def === 'core/bench@1');
  assert.equal(benches.length, 5, 'the given bench and four more');
  // the speaker stands 0.52 m behind the lectern's middle, turned with it: (0, 4.52); a bench's +z points there
  for (const b of benches.slice(1)) assert.ok(Math.abs(Math.atan2(0 - b.p[0], 4.52 - b.p[2]) - b.r) < 1e-5, b.name);
  const speakers = CAST.filter((p) => p.part === 'speaker'), listeners = CAST.filter((p) => p.part === 'listener');
  assert.deepEqual([CAST.length, speakers.length, listeners.length], [16, 2, 14]);
  assert.ok(speakers[1].join_s < speakers[0].leave_s, 'the second speaker asks while the first holds the lectern');
  const seatedAt = (s) => listeners.filter((p) => p.join_s <= s && p.leave_s > s).length;
  assert.ok(seatedAt(155) > 12, 'more listeners than the twelve places after the late arrivals');
  assert.ok(seatedAt(200) <= 12, 'room for all after the one-talk listeners leave');
  assert.ok(Math.max(...CAST.map((p) => p.start_s)) - Math.min(...CAST.map((p) => p.start_s)) <= 150);
  assert.equal(CAST[DISCONNECTS].part, 'listener');
  assert.ok(CAST[DISCONNECTS].join_s < 200 && CAST[DISCONNECTS].leave_s > 200, 'seated at the disconnect');
  // the options the case takes, before anything starts
  const opt = (o) => (k, d) => (k in o ? o[k] : d);
  assert.equal(chosen(opt({ case: 'full-hall' })).cast, CAST);
  assert.throws(() => chosen(opt({ case: 'full-hall', seats: '17' })), /16 seats at most/);
  assert.throws(() => chosen(opt({ case: 'conference', disconnect: '200' })), /no --disconnect/);
  assert.throws(() => chosen(opt({ case: 'conference', record: '60' })), /no --record/);
});

test('the clip: each seat its own body, and a moving camera over the whole run', () => {
  assert.equal(new Set(HALL_BODIES).size, CAST.length, 'sixteen different bodies');
  assert.deepEqual(castArgs(6, CAST, HALL_BODIES).slice(-2), ['--body', 'look:woman']);
  assert.ok(CAST.every((p, k) => p.part !== 'speaker' || HALL_BODIES[k].startsWith('look:')), 'a speaker is a humanoid: the lectern has a stand point for that size only');
  assert.ok(!castArgs(6).includes('--body'), 'no body without a catalogue');
  const opt = (o) => (k, d) => (k in o ? o[k] : d);
  assert.equal(chosen(opt({ case: 'full-hall', camera: 'path', bodies: 'b' })).path, HALL_PATH);
  assert.throws(() => chosen(opt({ case: 'rack-bay', camera: 'path' })), /--camera: fixed$/);
  assert.throws(() => chosen(opt({ case: 'rack-bay', bodies: 'b' })), /no --bodies/);
  const at = HALL_PATH.map((k) => k.at);
  assert.ok(at.every((t, i) => !i || t - at[i - 1] >= 10), 'no cut: every move takes ten seconds or more');
  assert.ok(at.at(-1) >= Math.max(...CAST.map((p) => p.leave_s)), 'the camera moves until everyone has left');
  assert.ok(HALL_PATH.every((k) => k.position[1] >= 2.3), 'above the benches\' heads');
});

test('a seat walks to its own open ground before it wears its body, and keeps the world\'s answer', async () => {
  const said = [], rows = [];
  const answers = { walk: { phase: 'arrived' }, wear: { ok: true, sequence: 7 }, receipt: { receipt: { answers: [{ answer: 'accepted' }, { answer: 'refused', reason: 'body-does-not-fit' }] } } };
  const r = await wear({ cli: async (...w) => { said.push(w.join(' ')); return answers[w[0]]; }, body: 'duck', away: [7, -2], record: (row, a) => rows.push({ ...row, ok: a?.ok !== false, code: a?.code }), nap: async () => {} });
  assert.equal(r, 'refused');
  assert.deepEqual(said, ['walk 7,-2 --wait', 'wear duck', 'receipt 7']);
  assert.deepEqual(rows.at(-1), { command: 'wear duck: refused', ok: false, code: 'body-does-not-fit' });
  // a walk still going when its --wait returned (its owner's message came) is waited for; a body still in use is tried again
  said.length = 0;
  let n = 0;
  const later = { walk: { phase: 'running', stillRunning: true, sequence: 3 }, wear: { ok: true, sequence: 8 } };
  const receipts = { 3: () => ({ receipt: { going: ++n < 3, answers: [] } }), 8: () => ({ receipt: { answers: [n++ < 4 ? { answer: 'refused', reason: 'body-change-in-use' } : { answer: 'receipt' }] } }) };
  const r2 = await wear({ cli: async (...w) => { said.push(w.join(' ')); return w[0] === 'receipt' ? receipts[w[1]]() : later[w[0]]; }, body: 'duck', away: [7, -2], record: () => {}, nap: async () => {} });
  assert.equal(r2, 'receipt');
  assert.deepEqual(said, ['walk 7,-2 --wait', 'receipt 3', 'receipt 3', 'receipt 3', 'wear duck', 'receipt 8', 'wear duck', 'receipt 8']);  said.length = 0;
  assert.equal(await wear({ cli: async (...w) => { said.push(w.join(' ')); return { ok: true }; }, body: 'look:woman', away: [7, -2], record: () => {}, nap: async () => {} }), 'receipt');
  assert.deepEqual(said, ['look set woman'], 'a look is put on where the Soul stands');
});
