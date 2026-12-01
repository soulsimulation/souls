// #5375 (T5 of #5269): `look`'s `to_join`, `join <id> [place|any]` and `carry open <load> --to <bay> <slot>`, read from
// copy rows and the kind entries as the daemon holds them, and their steps driven against a recorded daemon.
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { requestOf } from '../cli/souls.mjs';
import { carryIntents, nextStep, placer } from '../carry/carry.mjs';
/** The strangers' rule for the command in a line (tools/playtest/arena/new-engine/strangers-policy.mjs `commandIn`): its
 *  last backquoted span, else the words after its last ": "; none with a placeholder or a choice. */
const commandIn = (line) => {
  const q = [...String(line).matchAll(/`([^`]+)`/g)].map((m) => m[1].trim()), t = String(line);
  const cmd = q.length ? q.at(-1) : t.includes(': ') ? t.slice(t.lastIndexOf(': ') + 2).trim() : null;
  return cmd && !/[<>|]/.test(cmd) && /^[a-z][a-z-]*( |$)/.test(cmd) ? cmd : null;
};
import { slotsCard } from './members.mjs';
import { HOLD_WAIT, busyIn, crewLoad, fillsLast, joinPlan, joinSteps, memberNext, openNear, openSteps, requiredRoles, toJoinLines, wantedNear } from './join.mjs';

const ROOT = join(import.meta.dirname, '../../../../content/kinds');
const read = (f) => JSON.parse(readFileSync(join(ROOT, 'construction', `${f}.json`), 'utf8'));
const kinds = Object.fromEntries(['carry', 'rack_beam', 'rack_upright', 'rack_bay', 'frame_stand'].map((f) => { const e = read(f); return [e.kind, e]; }));
const id = (n) => `${'ab'.repeat(16)}-${n}`;
const DANCE = 'eden:dance_together';
// What the world serves of each kind (`souls-activities/1`): its roles in order, with how many places each has.
const served = { format: 'souls-activities/1', activities: [
  { kind: 'mars:carry', name: 'mars:carry_activity@1220aa', word: 'carry', roles: [{ role: 'mars:front', most: 1 }, { role: 'mars:back', most: 1 }, { role: 'mars:side', most: 4 }] },
  { kind: DANCE, name: `${DANCE}_activity@1220bb`, word: 'dance-together', roles: [{ role: 'eden:lead', most: 1 }, { role: 'eden:partner', most: 7 }] },
] };
const [ground, ada, bo, cy, me, frame, frame2, bay, stand, crew, dance, mineCrew] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map(id);
const body = (n, name, x, z, soul = id(100 + n)) => [id(n), { id: id(n), name, kind: 'souls:body', soul, parent: ground, pos: [x * 1e6, 0, z * 1e6] }];
const rowsOf = (more = []) => new Map([
  [ground, { id: ground, kind: 'eden:ground', name: 'ground', parent: null }],
  body(2, 'Ada', 0, 0), body(3, 'Bo', 3, 0), body(4, 'Cy', 30, 0), body(5, 'Me', 6, 0, id(99)),
  [stand, { id: stand, name: 'frame stand', kind: 'mars:frame_stand', parent: ground, pos: [0, 0, 2e6] }],
  [frame, { id: frame, name: 'rack frame 1', kind: 'mars:rack_upright', parent: stand, pos: [0, 0, 0] }],
  [frame2, { id: frame2, name: 'rack frame 2', kind: 'mars:rack_upright', parent: ground, pos: [20e6, 0, 0] }],
  [bay, Object.defineProperty({ id: bay, name: 'rack bay', kind: 'mars:rack_bay', parent: ground, pos: [10e6, 0, 10e6] }, 'waits',
    { value: new Map([[1, []], [2, []], [3, [1, 2]], [4, [1, 2]], [5, [1, 2]], [6, [1, 2]]]) })],
  ...more,
]);
const mine = [id(99), me];
const entryOf = (r) => (r ? kinds[r.entry ?? r.kind] : null);
const metresOf = (rows) => (k) => { const r = rows.get(k), m = rows.get(me); return r?.pos ? Math.hypot(r.pos[0] - m.pos[0], r.pos[2] - m.pos[2]) / 1e6 : undefined; };
const atOf = (rows) => placer(rows, () => null, entryOf);
const withGoal = (row, g) => Object.defineProperty(row, 'goal', { value: g });

test('T5.1: look lists each open activity near with its exact join, and each wanted step with its exact carry open', () => {
  const rows = rowsOf([
    [crew, withGoal({ id: crew, name: 'carry 10', kind: 'mars:carry_activity', parent: ground, started: false, members: [{ role: 'mars:front', body: ada, soul: id(102) }] }, { bay, slot: 1 })],
    [dance, { id: dance, name: 'dance', kind: `${DANCE}_activity`, parent: ground, started: true, members: [{ role: 'eden:lead', body: bo, soul: id(103) }] }],
  ]);
  const metres = metresOf(rows), open = openNear(rows, { served, kinds, mine, metres, entryOf });
  assert.deepEqual(open.map((a) => a.id), [dance, crew], 'nearest first');
  const cards = [{ row: rows.get(bay), entry: kinds['mars:rack_bay'], card: slotsCard(rows, rows.get(bay), kinds['mars:rack_bay'], () => null, (k) => kinds[k]) }];
  const wanted = wantedNear(rows, cards, { metres, entryOf, kinds });
  const lines = toJoinLines(open, wanted, { nameOf: (k) => rows.get(k)?.name ?? k });
  assert.deepEqual(lines, [
    `Bo's dance-together (${dance}, 3 m, started) has free places: partner (7): \`join ${dance}\``,
    `Ada opened a carry crew to bring a rack upright to rack bay, slot upright_a (${crew}, 6 m, 1 of 2 hands); free places: back, side (4): \`join ${crew}\``,
    // E303: the bay's count line; upright_a has a crew bringing it, so upright_b is the place listed, with the frame
    // nearest that fits.
    `rack bay (${bay}, 11 m): 0 of 6 places filled, 1 being brought, 1 more can be filled now: \`look ${bay}\``,
    `upright_b of rack bay: a rack upright, 2 hands, a loose one 6 m away (${frame}): \`carry open ${frame} --to ${bay} upright_b\``,
  ]);
  // The frame an open crew is for is not offered to a second crew.
  assert.deepEqual(wantedNear(rows, cards, { metres, entryOf, kinds, claimed: new Set([frame]) }).flatMap((w) => w.places.map((p) => p.part.id)), [frame2]);
  // A crew this Soul is in, one whose load is up, or one with all the hands its load takes is not listed.
  const full = rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: ground, members: [{ role: 'mars:front', body: ada }, { role: 'mars:back', body: bo }] }],
    [frame, { id: frame, name: 'rack frame 1', kind: 'mars:rack_upright', parent: crew }]]);
  assert.deepEqual(openNear(full, { served, kinds, mine, metres: metresOf(full), entryOf }), []);
  const inIt = rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: ground, members: [{ role: 'mars:front', body: me }] }]]);
  assert.deepEqual(openNear(inIt, { served, kinds, mine, metres: metresOf(inIt), entryOf }), []);
  assert.equal(busyIn(inIt, mine)?.id, crew, 'and the daemon lists nothing to join while it is in one');
  // A slot the world says waits on others is no wanted step; a bay with no slot that can be filled now lists no place.
  const waiting = rowsOf();
  waiting.get(bay).waits.set(1, [3]).set(2, [3]);
  const card = slotsCard(waiting, waiting.get(bay), kinds['mars:rack_bay'], () => null, (k) => kinds[k]);
  assert.deepEqual(wantedNear(waiting, [{ row: waiting.get(bay), entry: kinds['mars:rack_bay'], card }], { metres: metresOf(waiting), entryOf, kinds }).map((w) => [w.now, w.places]), [[0, []]]);
  // Each line's command is the one the strangers' policy runs: no placeholder, no choice, at most 12 words.
  for (const l of lines) assert.match(l, /: `(join|carry open|look) [^`<>|]+`$/);
});

test('T5.2: join plans the place, by its plain name or any, and where to walk; its refusals name the free places', () => {
  const rows = rowsOf([[crew, withGoal({ id: crew, kind: 'mars:carry_activity', parent: ground, started: false, members: [{ role: 'mars:front', body: ada, soul: id(102) }] }, { bay, slot: 1 })],
    [dance, { id: dance, kind: `${DANCE}_activity`, parent: ground, started: true, members: [{ role: 'eden:lead', body: cy, soul: id(104) }] }]]);
  const ctx = { served, mine, me, at: atOf(rows), entryOf, kinds };
  // A crew: the first free place in the kind's order, at the end of the load its opener stands at (the goal's part).
  assert.deepEqual(joinPlan(rows, { activity: crew }, ctx), { activity: crew, word: 'carry', role: 'mars:back', place: 'back', crew: true, load: frame, walk: { carry: { thing: frame, end: 'back' } } });
  assert.deepEqual(joinPlan(rows, { activity: crew, place: 'side' }, ctx).walk, { carry: { thing: frame, end: 'side1' } });
  assert.deepEqual(joinPlan(rows, { activity: crew, place: 'front' }, ctx), { code: 'role-taken', detail: 'front by Ada; free: back, side (4)' });
  assert.equal(joinPlan(rows, { activity: crew, place: 'top' }, ctx).code, 'role-unknown');
  const two = rowsOf([[crew, withGoal({ id: crew, kind: 'mars:carry_activity', parent: ground, members: [{ role: 'mars:front', body: ada }, { role: 'mars:back', body: bo }] }, { bay, slot: 1 })]]);
  assert.equal(joinPlan(two, { activity: crew }, { ...ctx, at: atOf(two) }).code, 'carry-crew-full', 'a frame takes two');
  // Set down, its goal is cleared: the frame its opener stands at still says it takes two.
  const down = rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: ground, members: [{ role: 'mars:front', body: ada }, { role: 'mars:back', body: bo }] }]]);
  assert.equal(joinPlan(down, { activity: crew }, { ...ctx, at: atOf(down) }).code, 'carry-crew-full');
  assert.deepEqual(openNear(down, { served, kinds, mine, metres: metresOf(down), entryOf, at: atOf(down) }), []);
  // Another activity: beside its opener, 1 m short of it, the world walking the joiner to its stand.
  const d = joinPlan(rows, { activity: dance, place: 'any' }, ctx);
  assert.deepEqual({ ...d, walk: d.walk.point.map((v) => Math.round(v / 1e3)) }, { activity: dance, word: 'dance-together', role: 'eden:partner', place: 'partner', crew: false, walk: [29000, 0] });
  assert.equal(joinPlan(rows, { activity: id(77) }, ctx).code, 'activity-missing');
  assert.equal(joinPlan(rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: ground, members: [{ role: 'mars:front', body: me }] }]]), { activity: crew }, ctx).code, 'already-member');
  // In one activity already (its own crew), it joins no other.
  const busy = rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: ground, members: [{ role: 'mars:front', body: ada }] }],
    [mineCrew, { id: mineCrew, kind: 'mars:carry_activity', parent: ground, members: [{ role: 'mars:front', body: me }] }]]);
  assert.deepEqual(joinPlan(busy, { activity: crew }, ctx), { code: 'join-already-in', detail: `you are in carry (${mineCrew}): finish it, or leave it first (carry leave ${mineCrew})` });
  // The join that fills the last required place starts it.
  const required = requiredRoles(kinds['mars:carry'], 'mars');
  assert.deepEqual(required, ['mars:front', 'mars:back']);
  assert.equal(fillsLast({ members: [{ role: 'mars:front' }] }, required), false);
  assert.equal(fillsLast({ members: [{ role: 'mars:front' }, { role: 'mars:back' }] }, required), true);
  assert.equal(fillsLast({ started: true, members: [{ role: 'mars:front' }, { role: 'mars:back' }] }, required), false);
});

/** A recorded daemon: each request kept, answered by `reply(request)`. */
const recorder = (reply) => { const asked = []; const ask = async (r) => { asked.push(r); return reply(r); }; return { asked, ask, end: ask }; };

test('T5.2, T5.5: join walks to the place, joins and starts it in one call, then holds wait; a taken any is asked once more', async () => {
  const plan = { ok: true, activity: crew, word: 'carry', role: 'mars:back', place: 'back', walk: { carry: { thing: frame, end: 'back' } } };
  const d = recorder((r) => (r.step === 'plan' ? plan : r.step === 'start' ? { ok: true, phase: 'done', sequence: 9 } : { ok: true, phase: 'done', sequence: 8 }));
  const a = await joinSteps(d.ask, { activity: crew }, d.end);
  assert.deepEqual(d.asked, [{ op: 'join', step: 'plan', activity: crew }, { op: 'carry', do: 'grip', thing: frame, end: 'back', raise: true },
    { op: 'join', step: 'take', activity: crew, role: 'mars:back' }, { op: 'join', step: 'start', activity: crew }]);
  assert.deepEqual(a, { ok: true, joined: crew, word: 'carry', place: 'back', started: true, next: HOLD_WAIT });
  // `next` is a command the strangers' policy runs: `wait`.
  assert.match(a.next, /`wait`/);
  let takes = 0;
  const raced = recorder((r) => (r.step === 'plan' ? (r.place === 'any' ? { ...plan, role: 'mars:side', place: 'side' } : plan)
    : r.step === 'take' ? (takes++ ? { ok: true } : { ok: false, code: 'role-taken', detail: 'mars:back by x; free: mars:side (4)' }) : r.step === 'start' ? { ok: true, start: false } : { ok: true }));
  const b = await joinSteps(raced.ask, { activity: crew }, raced.end);
  assert.equal(b.place, 'side');
  assert.equal(b.started, undefined, 'not this join that starts it');
  // T5.4: refused, nothing is joined and the answer says the activity is as it was.
  const no = recorder((r) => (r.step === 'plan' ? plan : r.op === 'carry' ? { ok: true } : { ok: false, code: 'together.too-far', detail: 'far' }));
  assert.deepEqual(await joinSteps(no.ask, { activity: crew, place: 'back' }, no.end), { ok: false, code: 'together.too-far', detail: 'far', joined: false, note: `not joined: carry (${crew}) is as it was` });
  // A walk the crowd stopped short still joins, from where it ended; the world checks the distance.
  const short = recorder((r) => (r.step === 'plan' ? plan : r.op === 'carry' ? { ok: false, phase: 'refused', code: 'walk.stopped-short' } : r.step === 'start' ? { ok: true, start: false } : { ok: true }));
  const now = { sleep: async () => {} };
  assert.equal((await joinSteps(short.ask, { activity: crew }, short.end, now)).walked, 'walk.stopped-short: joined from where the walk ended');
  // #5377: joined short, it walks on to its end once more after the join (twice at most), so the take is not refused
  assert.equal(short.asked.filter((r) => r.op === 'carry').length, 3);
  let grips = 0;
  const clears = recorder((r) => (r.step === 'plan' ? plan : r.op === 'carry' ? (grips++ ? { ok: true } : { ok: false, phase: 'refused', code: 'walk.stopped-short' }) : r.step === 'start' ? { ok: true, start: false } : { ok: true }));
  const c = await joinSteps(clears.ask, { activity: crew }, clears.end, now);
  assert.equal(c.walked, undefined, 'at its end after all');
  assert.deepEqual(clears.asked.map((r) => r.op + (r.step ?? r.do)), ['joinplan', 'carrygrip', 'jointake', 'carrygrip', 'joinstart']);
  const stuck = recorder((r) => (r.step === 'plan' ? plan : { ok: false, phase: 'refused', code: 'move.blocked' }));
  assert.match((await joinSteps(stuck.ask, { activity: crew }, stuck.end)).note, /could not walk to the back place: not joined/);
});

test('T5.3: carry open walks to the front, proposes the crew, joins it at the front and names its goal', async () => {
  // The intents: the crew proposed on the open ground by the name the world serves it by; the goal as bay and slot number.
  const ctx = { ns: 'mars', ground, kinds, me, served, placeOf: atOf(rowsOf()), kindOf: (k) => rowsOf().get(k)?.kind };
  assert.deepEqual(carryIntents({ do: 'open', load: frame }, ctx), [{ verb: 'activity:propose', target: ground, params: { 1: 'mars:carry_activity@1220aa' } }]);
  // #5377: the load goes with the goal (parameter 3), so the world writes it on the crew for every Soul near to read
  assert.deepEqual(carryIntents({ do: 'goal', crew, into: bay, slot: 'upright_b', load: frame }, ctx), [{ verb: 'carry:goal', target: crew, params: { 1: bay, 2: 2, 3: frame } }]);
  assert.deepEqual(carryIntents({ do: 'goal', crew, into: bay, slot: 'upright_b' }, ctx), [{ verb: 'carry:goal', target: crew, params: { 1: bay, 2: 2 } }]);
  assert.equal(carryIntents({ do: 'goal', crew, into: bay, slot: 'nowhere' }, ctx).code, 'part-slot-unknown');
  const d = recorder((r) => (r.do === 'list' ? { ok: true, crews: [{ id: id(40), with: [{ name: 'Bo' }] }, { id: crew, with: [] }] }
    : r.do === 'open' ? { ok: true, phase: 'done', before: [id(40)] } : { ok: true, phase: 'done', next: r.do === 'goal' ? 'you lead it: hold `wait`' : undefined }));
  const a = await openSteps(d.ask, { load: frame, bay, slot: 'upright_a' }, d.end, { sleep: async () => {} });
  assert.deepEqual(d.asked, [{ op: 'carry', do: 'grip', thing: frame, end: 'front', raise: true }, { op: 'carry', do: 'open', load: frame }, { op: 'carry', do: 'list' },
    { op: 'join', step: 'take', activity: crew, role: 'front' }, { op: 'carry', do: 'goal', crew, into: bay, slot: 'upright_a', load: frame }]);
  assert.deepEqual(a, { ok: true, crew, load: frame, goal: { bay, slot: 'upright_a' }, next: 'you lead it: hold `wait`' });
  // A refused goal leaves the crew it opened, so nothing is left open, and says so.
  const r = recorder((q) => (q.do === 'list' ? { ok: true, crews: [{ id: crew, with: [] }] } : q.do === 'open' ? { ok: true, before: [] }
    : q.do === 'goal' ? { ok: false, code: 'slot.occupied', detail: 'slot 1 holds x' } : { ok: true }));
  const refused = await openSteps(r.ask, { load: frame, bay, slot: 'upright_a' }, r.end, { sleep: async () => {} });
  assert.deepEqual(r.asked.at(-1), { op: 'carry', do: 'leave', crew });
  assert.deepEqual({ code: refused.code, opened: refused.opened, note: refused.note }, { code: 'slot.occupied', opened: false, note: 'the goal was refused: you left the crew you opened, so nothing is left open' });
  // The command line: carry open <load> --to <bay> <slot>; join <id> [place].
  assert.deepEqual(requestOf(['carry', 'open', frame, '--to', bay, 'upright_a']).req, { op: 'carry', do: 'open', load: frame, bay, slot: 'upright_a' });
  assert.equal(requestOf(['carry', 'open', frame]).refused, 'carry-usage');
  assert.deepEqual(requestOf(['join', crew, 'side']).req, { op: 'join', activity: crew, place: 'side' });
  assert.equal(requestOf(['join']).refused, 'join-usage');
});

test('T5.5: a member who does not lead holds wait; the opener waits for its hands, then takes the load it opened for', () => {
  const members = [{ role: 'mars:front', body: me, soul: id(99) }, { role: 'mars:back', body: ada, soul: id(102) }];
  const rows = rowsOf([[crew, withGoal({ id: crew, kind: 'mars:carry_activity', parent: ground, started: true, members }, { bay, slot: 1 })]]);
  const ctx = { mine, entryOf, kinds, opened: (k) => (k === crew ? frame : null) };
  assert.equal(memberNext(rows, crew, 'started', ctx), `every hand is in: take it: \`part take ${crew} ${frame}\``);
  const noGoal = rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: ground, started: true, members }]]);
  assert.equal(memberNext(noGoal, crew, 'started', ctx), `every hand is in: take it: \`part take ${crew} ${frame}\``);
  assert.equal(memberNext(rows, crew, 'joined', { ...ctx, mine: [id(102), ada] }), HOLD_WAIT);
  const one = rowsOf([[crew, withGoal({ id: crew, kind: 'mars:carry_activity', parent: ground, started: false, members: members.slice(0, 1) }, { bay, slot: 1 })]]);
  assert.equal(memberNext(one, crew, 'joined', ctx), 'you lead it, 1 of 2 hands in: hold `wait` until they join');
  // Once it holds its load each step's answer says the next; an activity that is over sends the member to look.
  const held = rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: ground, started: true, members }], [frame, { id: frame, name: 'f', kind: 'mars:rack_upright', parent: crew }]]);
  assert.equal(memberNext(held, crew, 'joined', ctx), null);
  assert.equal(memberNext(new Map(), crew, 'ended', ctx), 'it is over: `look`');
  // Each step's next reads, by the strangers' own rule, as the one command meant (the review of #5494).
  const goal = { bay, slot: 'upright_a' };
  assert.equal(commandIn(nextStep({ kind: 'part', do: 'take', crew }, { goal })), `carry to ${crew} ${bay} upright_a`);
  assert.equal(commandIn(nextStep({ do: 'to', crew, where: bay }, { goal })), `part put ${crew} ${bay} upright_a`);
  assert.equal(commandIn(nextStep({ kind: 'part', do: 'put', crew, into: bay }, { bay: { built: '1 of 6 slots filled', left: ['upright_b'] } })), 'wait');
  assert.equal(commandIn(nextStep({ kind: 'part', do: 'put', crew, into: 'here' })), `carry leave ${crew}`);
  assert.equal(commandIn(nextStep({ do: 'set-down', crew })), `carry leave ${crew}`);
  assert.equal(commandIn(HOLD_WAIT), 'wait');
  assert.equal(memberNext(rows, mineCrew, 'joined', ctx), null);
  // Seated, the crew's node is under the part, holding it (the review of #5494): no take for its opener, and no join
  // line or join for anyone near.
  const seated = rowsOf([[crew, { id: crew, kind: 'mars:carry_activity', parent: frame, started: true, members: members.slice(0, 1) }]]);
  assert.equal(memberNext(seated, crew, 'left', ctx), null);
  const near = { served, kinds, mine: [id(103), bo], metres: metresOf(seated), entryOf, at: atOf(seated) };
  assert.deepEqual(openNear(seated, near), []);
  assert.equal(joinPlan(seated, { activity: crew }, { ...near, me: bo }).code, 'carry-holding');
});

test('#5377: a crew whose node names its load is for that load, not the nearest one to its opener', () => {
  const near = { id: crew, kind: 'mars:carry_activity', parent: ground, members: [{ body: ada, role: 'mars:front' }] };
  const rows = rowsOf([[crew, near]]);
  // with no load named, the nearest to its opener (the frame on the stand, 2 m off Ada)
  assert.equal(crewLoad(rows, rows.get(crew), { at: atOf(rows), entryOf })?.id, frame);
  Object.defineProperty(near, 'load', { value: frame2 });
  assert.equal(crewLoad(rows, rows.get(crew), { at: atOf(rows), entryOf })?.id, frame2);
});

test('#5377: a take refused with the front past its reach walks the front to the point the world names', async () => {
  const { nextOf } = await import('../cli/souls.mjs');
  const req = { kind: 'part', do: 'take', crew, part: bay };
  const answer = { ok: false, code: 'part.grip-out-of-reach', try: { act: `walk:${crew}` }, detail: 'the front stands 737 mm from grip_r at (-3081, 21395) mm; at most 700 mm; next: stand at (-3400, 21711) mm' };
  await nextOf(async () => ({ ok: true }), req, answer);
  assert.equal(answer.try, 'walk -3.4,21.711 --wait');
  const joiner = { ok: false, code: 'part.grip-out-of-reach', try: { act: `walk:${crew}` }, detail: 'Ed stands 900 mm from grip_l at (1, 2) mm; at most 700 mm; next: stand at (3, 4) mm' };
  await nextOf(async () => ({ ok: true }), req, joiner);
  assert.equal(joiner.try, undefined, 'another carrier: a try that only walks to its own crew is dropped (#5658: following it looped)');
});

test('#5612: the same put refused naming the other carrier gets the same suggestion', async () => {
  // worldd names the first carrier who cannot step clear; before #5612 it named the first one in the way. The words the
  // client matches, and their order, are the same in both.
  const { nextOf } = await import('../cli/souls.mjs');
  const { readableDetail } = await import('../daemon/refusal.mjs');
  const req = { kind: 'part', do: 'put', crew, into: bay, slot: 'upright_b' };
  const short = (x) => `${x.slice(0, 2)}:${x.split('-')[1]}`;
  const refused = async (who, at, place) => {
    const said = `${short(who)} holds ${short(frame)} and would stand where it goes (at ${at} m; its place ${place} m); next: carry to ${short(crew)} ${short(bay)} 2, then part put ${short(crew)} ${short(bay)} 2`;
    const detail = readableDetail(said, rowsOf().values());
    const answer = { ok: false, code: 'site.occupied', try: { act: `walk:${crew}` }, detail };
    await nextOf(async () => ({ ok: true }), req, answer);
    delete answer.detail;
    return { answer, detail };
  };
  const front = await refused(ada, '5.906,0.000', '5.935,0.000');
  const back = await refused(bo, '4.094,0.000', '4.065,0.000');
  assert.match(front.detail, /^Ada \(/);
  assert.match(back.detail, /^Bo \(/);
  assert.match(front.answer.next, new RegExp(`\`carry to ${crew} ${bay} upright_b\``));
  assert.deepEqual(back.answer, front.answer);
});

test('#5377: a put refused for one of its own holders on the site says to walk the crew to its places, then put', async () => {
  const { nextOf } = await import('../cli/souls.mjs');
  const req = { kind: 'part', do: 'put', crew, into: bay, slot: 'upright_b' };
  const answer = { ok: false, code: 'site.occupied', try: { act: `walk:${crew}` }, detail: `Di (x) holds rack-frame-1 (y) and would stand where it goes (at 6.650,21.444 m; its place 6.646,21.280 m); next: carry to carry_activity 8 (${crew}) rack-bay (${bay}) 2, then part put` };
  await nextOf(async () => ({ ok: true }), req, answer);
  assert.equal(answer.try, undefined);
  assert.match(answer.next, new RegExp(`\`carry to ${crew} ${bay} upright_b\``));
  const other = { ok: false, code: 'site.occupied', detail: 'Bo stands where rack-frame-1 would be' };
  await nextOf(async () => ({ ok: true }), req, other);
  assert.doesNotMatch(String(other.next ?? ''), /carry to/);
});

test('#5658: the opener of a crew for a lying part that is raised is told to raise it into its place, not take it', () => {
  const H = Math.SQRT1_2 * 2 ** 30;
  const members = [{ role: 'mars:front', body: me, soul: id(99) }, { role: 'mars:back', body: ada, soul: id(102) }];
  const lying = [frame2, { id: frame2, name: 'rack frame 2', kind: 'mars:rack_upright', parent: ground, pos: [20e6, 38_000, 0], rot: [H, H, 0, 0] }];
  const rows = rowsOf([lying, [crew, withGoal({ id: crew, kind: 'mars:carry_activity', parent: ground, started: true, members }, { bay, slot: 1 })]]);
  const ctx = { mine, entryOf, kinds, opened: (k) => (k === crew ? frame2 : null) };
  const next = memberNext(rows, crew, 'started', ctx);
  assert.equal(commandIn(next), `part raise ${crew} ${frame2} ${bay} upright_a`);
  // standing (no turn), it is taken as before
  const stood = rowsOf([[crew, withGoal({ id: crew, kind: 'mars:carry_activity', parent: ground, started: true, members }, { bay, slot: 1 })]]);
  assert.equal(commandIn(memberNext(stood, crew, 'started', ctx)), `part take ${crew} ${frame2}`);
});

test('#5658: a put refused with no way on named frees its part and its crew: set it down (then let go), or let go', async () => {
  const { nextOf } = await import('../cli/souls.mjs');
  const req = { op: 'carry', kind: 'part', do: 'put', crew, into: bay, slot: 'upright_a' };
  const list = (holds, clear_below = true) => async (r) => (r.do === 'list' ? { ok: true, crews: [{ id: crew, holds, clear_below }] } : null);
  // never a set-down named with a Soul where it would come down, or where that is not known
  for (const under of [false, null]) {
    const over = { ok: false, code: 'off-surface' };
    await nextOf(list([{ id: frame }], under), req, over);
    assert.equal(commandIn(over.next), 'wait');
  }
  const held = { ok: false, code: 'off-surface' };
  await nextOf(list([{ id: frame }]), req, held);
  assert.equal(commandIn(held.next), `carry set-down ${crew}`);
  const empty = { ok: false, code: 'part.grip-out-of-reach', note: 'the part was not taken, so nothing was put' };
  await nextOf(list([]), req, empty);
  assert.equal(commandIn(empty.next), `carry leave ${crew}`);
  // a refusal that names its own way on keeps it
  const tried = { ok: false, code: 'part.out-of-reach', try: 'walk 1,2 --wait' };
  await nextOf(list([{ id: frame }]), req, tried);
  assert.equal(tried.next, undefined);
});

test('#5658: a crew that holds its part always has a next step: the put after a walk that ended short, lining up again after a refused put, then down', async () => {
  const { nextOf } = await import('../cli/souls.mjs'), { PART_PUTS } = await import('../carry/carry.mjs');
  const list = (more) => async (r) => (r.do === 'list' ? { ok: true, crews: [{ id: crew, holds: [{ id: frame }], clear_below: true, ...more }] } : null);
  const walk = { op: 'carry', do: 'to', crew, where: bay, slot: 'beam_low_l' }, put = { op: 'carry', kind: 'part', do: 'put', crew, into: bay, slot: 'beam_low_l' };
  const short = { ok: false, code: 'goal-unreachable' };
  await nextOf(list({ tries: 1 }), walk, short);
  assert.equal(commandIn(short.next), `part put ${crew} ${bay} beam_low_l`);
  for (let n = 1; n < PART_PUTS; n++) {
    const again = { ok: false, code: 'part.grip-out-of-reach' };
    await nextOf(list({ tries: n }), put, again);
    assert.equal(commandIn(again.next), `carry to ${crew} ${bay} beam_low_l`, `after ${n} takes and puts`);
  }
  // never a loop: at the count, it comes down where that is clear, else it is carried clear first
  const last = { ok: false, code: 'part.grip-out-of-reach' };
  await nextOf(list({ tries: PART_PUTS }), put, last);
  assert.equal(commandIn(last.next), `carry set-down ${crew}`);
  const crowded = { ok: false, code: 'part.grip-out-of-reach' };
  await nextOf(list({ tries: PART_PUTS, clear_below: false, clear_spot: [1.5, 7.25] }), put, crowded);
  assert.equal(commandIn(crowded.next), `carry to ${crew} 1.5,7.25`);
  // nowhere clear to carry it: it is held, and the answer says why
  const held = { ok: false, code: 'part.grip-out-of-reach' };
  await nextOf(list({ tries: PART_PUTS, clear_below: false, clear_spot: null }), put, held);
  assert.equal(commandIn(held.next), 'wait');
  assert.match(held.next, /someone stands where it would come down/);
  // set down, take, put never loops: a next that takes it again, with the count run out and nothing held, is the leave
  const apart = { ok: false, code: 'souls:carriers-apart', detail: `x; next: part take ${crew} ${frame}` };
  const empty = (tries) => async (r) => (r.do === 'list' ? { ok: true, crews: [{ id: crew, holds: [], tries }] } : null);
  await nextOf(empty(PART_PUTS - 1), walk, apart);
  assert.equal(commandIn(apart.next), `part take ${crew} ${frame}`);
  const spent = { ok: false, code: 'souls:carriers-apart', detail: `x; next: part take ${crew} ${frame}` };
  await nextOf(empty(PART_PUTS), walk, spent);
  assert.equal(commandIn(spent.next), `carry leave ${crew}`);
  assert.match(spent.next, /times without going in/);
});

test('#5658: a refusal\'s try that only walks the Soul to its own crew is dropped (following it changes nothing and loops); any other try is kept', async () => {
  const { nextOf } = await import('../cli/souls.mjs');
  const req = { op: 'carry', kind: 'part', do: 'raise', crew, part: frame };
  const own = { ok: false, code: 'part.grip-out-of-reach', try: { act: `walk:${crew}` }, receipt: { try: { act: `walk:${crew}` } } };
  await nextOf(async () => ({ ok: true, crews: [] }), req, own);
  assert.equal(own.try, undefined);
  assert.equal(own.receipt.try, undefined);
  const other = { ok: false, code: 'part.grip-out-of-reach', try: { act: `walk:${frame}` } };
  await nextOf(async () => ({ ok: true, crews: [] }), req, other);
  assert.deepEqual(other.try, { act: `walk:${frame}` });
});

test('#5658: three puts of one part into a place, counted by the part: a take, a raise or a put on the ground never counts, and a part taken again keeps its count', async () => {
  const { PART_PUTS, putsCounted } = await import('../carry/carry.mjs');
  assert.equal(PART_PUTS, 3);
  const put = { kind: 'part', do: 'put', crew, into: bay, slot: 'beam_low_l' };
  let tries = {};
  for (const req of [{ kind: 'part', do: 'take', crew, part: frame }, { kind: 'part', do: 'raise', crew, part: frame }, { kind: 'part', do: 'put', crew, at: [1, 2] }, { do: 'to', crew }]) tries = putsCounted(tries, req, frame);
  assert.deepEqual(tries, {});
  tries = putsCounted(putsCounted(tries, put, frame), put, frame);
  assert.equal(tries[frame], 2);
  // set down, taken again by another crew of this Soul's: the same part, the same count, and the third put is its last
  tries = putsCounted(tries, { kind: 'part', do: 'take', crew: frame2, part: frame }, frame);
  tries = putsCounted(tries, { ...put, crew: frame2 }, frame);
  assert.equal(tries[frame], PART_PUTS);
  // another part has its own count
  assert.equal(putsCounted(tries, put, frame2)[frame2], 1);
  assert.equal(putsCounted(tries, put, frame2)[frame], PART_PUTS);
});

test('#5658: carry open still opens its crew when the walk to the load ended short; any other refused walk opens nothing', async () => {
  const run = async (code) => {
    const asked = [];
    const end = async (r) => { asked.push(r.do ?? r.step); return r.do === 'grip' ? { ok: false, code } : r.do === 'open' ? { ok: true, before: [] } : { ok: true }; };
    const got = await openSteps(async () => ({ ok: true, crews: [{ id: crew, with: [] }] }), { load: frame, bay, slot: 'upright_a' }, end, { sleep: async () => {} });
    return { got, asked };
  };
  const short = await run('walk.stopped-short');
  assert.equal(short.got.ok, true);
  assert.equal(short.got.crew, crew);
  assert.deepEqual(short.asked, ['grip', 'open', 'take', 'goal']);
  const refused = await run('walk.no-ground-there');
  assert.equal(refused.got.opened, false);
  assert.deepEqual(refused.asked, ['grip']);
});
