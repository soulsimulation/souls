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
import { HOLD_WAIT, busyIn, crewLoad, fillsLast, floorLink, joinPlan, joinSteps, memberNext, openNear, openSteps, requiredRoles, rolesOf, spaceOf, toJoinLines, wantedNear } from './join.mjs';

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
  assert.deepEqual(d.asked, [{ op: 'join', step: 'plan', activity: crew }, { op: 'carry', do: 'grip', thing: frame, end: 'back' },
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
  assert.deepEqual(d.asked, [{ op: 'carry', do: 'grip', thing: frame, end: 'front' }, { op: 'carry', do: 'open', load: frame }, { op: 'carry', do: 'list' },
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
  assert.deepEqual(joiner.try, { act: `walk:${crew}` }, 'another carrier: the world\'s own try');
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

// #5673: a thing with roles (the hall's lecture): `look`'s offer line, `join <id> [role|any]` and `leave <id>`, each
// by the entry's own forms. Rows as the copy gives them: the lecture's links by kind (`linked`), a seated body's slot.
const KINDS = join(import.meta.dirname, '../../../../content/kinds');
const entryAt = (f) => JSON.parse(readFileSync(join(KINDS, f), 'utf8'));
const LECTURE = entryAt('hall/lecture.json'), BENCH = entryAt('seating/bench.json');
const rk = { [LECTURE.kind]: LECTURE, [BENCH.kind]: BENCH };
const [talk, benchL, benchR] = [40, 41, 42].map(id);
const hall = (linked = {}, seated = []) => {
  const rows = rowsOf([
    [talk, Object.defineProperty({ id: talk, name: 'presentation-lectern', kind: LECTURE.kind, parent: ground, pos: [0, 0, 4e6] }, 'linked', { value: linked })],
    [benchL, { id: benchL, name: 'audience-left', kind: BENCH.kind, parent: ground, pos: [-1.4e6, 0, 0] }],
    [benchR, { id: benchR, name: 'audience-right', kind: BENCH.kind, parent: ground, pos: [1.4e6, 0, 0] }],
  ]);
  for (const [who, bench, slot] of seated) Object.defineProperty(rows.get(who), 'slot', { value: slot }).parent = bench;
  return rows;
};
const roleCtx = (rows, as = me, ids = mine) => ({ served, kinds: rk, mine: ids, me: as, metres: metresOf(rows), entryOf: (r) => (r ? rk[r.entry ?? r.kind] : null), at: placer(rows, (k) => rows.get(k)?.slot ?? null, (r) => (r ? rk[r.entry ?? r.kind] : null)) });

test('#5673: look offers the lecture\'s roles with their free places and the exact join and leave, also when nobody opened anything', () => {
  const rows = hall(), ctx = roleCtx(rows), nameOf = (k) => rows.get(k)?.name ?? k;
  const open = openNear(rows, ctx);
  assert.deepEqual(open.map((a) => [a.id, a.thing, a.roles.map((r) => [r.role, r.enter, r.exit, r.free])]),
    [[talk, true, [['speaker', 'take_the_lectern', 'step_down', 1], ['listener', 'attend', 'leave', 4]]]], 'the forms that link and unlink each role, read from the entry');
  const [line] = toJoinLines(open, [], { nameOf });
  assert.equal(line, `the hall lecture (${talk}, 7.2 m) has free places: speaker, listener (4). Joining walks you to your place and you stay until you send \`leave ${talk}\`: \`join ${talk} speaker\` or \`join ${talk}\``);
  assert.equal(commandIn(line), `join ${talk}`, 'the strangers\' policy runs the plain join: a listener');
  // Ada speaking and one seat taken: the line says so; a Soul that holds a role is told how to go.
  const busy = hall({ 'eden:speaker': [ada], 'eden:listener': [bo] }, [[bo, benchL, 1]]);
  assert.equal(toJoinLines(openNear(busy, roleCtx(busy)), [], { nameOf: (k) => busy.get(k)?.name ?? k })[0],
    `the hall lecture (${talk}, 7.2 m, speaker Ada) has free places: listener (3). Joining walks you to your place and you stay until you send \`leave ${talk}\`: \`join ${talk}\``);
  const bos = roleCtx(busy, bo, [id(103), bo]);
  assert.equal(toJoinLines(openNear(busy, bos), [], { nameOf })[0], `you are the listener at the hall lecture (${talk}): stay as long as you like; to go: \`leave ${talk}\``);
});

test('#5673: join plans the form of the role asked, any takes a role nobody depends on, a refused join names the next step', () => {
  const rows = hall(), ctx = roleCtx(rows);
  assert.deepEqual(joinPlan(rows, { activity: talk, place: 'speaker' }, ctx),
    { thing: talk, word: 'hall lecture', role: 'speaker', place: 'speaker', form: 'take_the_lectern', act: [`take_the_lectern:${talk}`, 'place=lectern'] });
  // No role, or any: a listener, on the nearest free seat to this Soul (Me stands east: the right bench, its right end).
  const listen = { thing: talk, word: 'hall lecture', role: 'listener', place: 'listener', form: 'attend', act: [`attend:${talk}`, `seat=${benchR}/right`], seat: `${benchR}/right` };
  assert.deepEqual(joinPlan(rows, { activity: talk }, ctx), listen);
  assert.deepEqual(joinPlan(rows, { activity: talk, place: 'any' }, ctx), listen);
  assert.equal(joinPlan(rows, { activity: talk, skip: [`${benchR}/right`] }, ctx).seat, `${benchR}/left`, 'a seat taken on the way is skipped');
  // The speaker's place is taken: refused by name, with the free places and the command that joins one.
  const taken = hall({ 'eden:speaker': [ada] });
  assert.deepEqual(joinPlan(taken, { activity: talk, place: 'speaker' }, roleCtx(taken)),
    { code: 'role-taken', detail: `speaker by Ada; free: listener (4): \`join ${talk}\`` });
  assert.equal(joinPlan(taken, { activity: talk, place: 'juggler' }, roleCtx(taken)).code, 'role-unknown');
  const full = hall({}, [[ada, benchL, 1], [bo, benchL, 2], [cy, benchR, 1], [frame2, benchR, 2]]);
  assert.deepEqual(joinPlan(full, { activity: talk, place: 'listener' }, roleCtx(full)),
    { code: 'role-taken', detail: `listener has no free seat; free: speaker: \`join ${talk} speaker\`` });
  // A plain join or any never takes the speaker's place: it says the seats are full.
  const fullAny = { code: 'seats-full', detail: `the listener places at the hall lecture (${talk}) are full; a plain join never takes the speaker place; free: speaker: \`join ${talk} speaker\`` };
  assert.deepEqual(joinPlan(full, { activity: talk }, roleCtx(full)), fullAny);
  assert.deepEqual(joinPlan(full, { activity: talk, place: 'any' }, roleCtx(full)), fullAny);
  assert.equal(toJoinLines(openNear(full, roleCtx(full)), [], { nameOf: (k) => k })[0].match(/`join [^`]*`/g).join(), `\`join ${talk} speaker\``, 'no plain join on the line');
  // #5709: nothing free at all (a speaker and every seat): still the next step, by name
  const packed = hall({ 'eden:speaker': [frame] },[[ada, benchL, 1], [bo, benchL, 2], [cy, benchR, 1], [frame2, benchR, 2]]);
  assert.deepEqual(joinPlan(packed, { activity: talk }, roleCtx(packed)),
    { code: 'seats-full', detail: `the listener places at the hall lecture (${talk}) are full; a plain join never takes the speaker place; free: none; a place frees when its holder leaves: \`wait\`, then \`join ${talk}\`` });
  // In a role already: no second join; leave sends the form only that role may send.
  const mineL = hall({ 'eden:listener': [me] }, [[me, benchR, 2]]);
  assert.equal(joinPlan(mineL, { activity: talk }, roleCtx(mineL)).code, 'already-joined');
  assert.deepEqual(joinPlan(mineL, { activity: talk, leave: true }, roleCtx(mineL)), { thing: talk, word: 'hall lecture', role: 'listener', form: 'leave', act: [`leave:${talk}`] });
  const mineS = hall({ 'eden:speaker': [me] });
  assert.deepEqual(joinPlan(mineS, { activity: talk, leave: true }, roleCtx(mineS)).act, [`step_down:${talk}`]);
  assert.deepEqual(joinPlan(rows, { activity: talk, leave: true }, ctx), { code: 'not-joined', detail: `you hold no place at the hall lecture (${talk}): \`look\`` });
});

test('#5673: join and leave send the one form, waited for to its end; a seat taken on the way is asked once more', async () => {
  const plan = { ok: true, thing: talk, word: 'hall lecture', role: 'listener', place: 'listener', form: 'attend', act: [`attend:${talk}`, `seat=${benchR}/right`], seat: `${benchR}/right` };
  const d = recorder((r) => (r.op === 'join' ? plan : { ok: true, phase: 'done', sequence: 7 }));
  assert.deepEqual(await joinSteps(d.ask, { activity: talk }, d.end),
    { ok: true, joined: talk, word: 'hall lecture', role: 'listener', seat: `${benchR}/right`, next: 'you are the listener: hold `wait` as long as you stay', to_go: `leave ${talk}` });
  assert.deepEqual(d.asked, [{ op: 'join', step: 'plan', activity: talk }, { op: 'act', acts: [`attend:${talk}`, `seat=${benchR}/right`] }]);
  let acts = 0;
  const raced = recorder((r) => (r.op === 'join' ? (r.skip ? { ...plan, act: [`attend:${talk}`, `seat=${benchR}/left`], seat: `${benchR}/left` } : plan)
    : acts++ ? { ok: true, phase: 'done' } : { ok: false, code: 'slot-taken', detail: 'taken' }));
  assert.equal((await joinSteps(raced.ask, { activity: talk }, raced.end)).seat, `${benchR}/left`);
  assert.deepEqual(raced.asked[2], { op: 'join', step: 'plan', activity: talk, skip: [`${benchR}/right`] });
  // Any other refusal of a listener's join ends it with its own words: no new plan.
  const other = recorder((r) => (r.op === 'join' ? plan : { ok: false, code: 'link-full', detail: 'full' }));
  assert.equal((await joinSteps(other.ask, { activity: talk }, other.end)).code, 'link-full');
  assert.equal(other.asked.filter((r) => r.op === 'join').length, 1, 'planned once');
  const no = recorder((r) => (r.op === 'join' ? { ...plan, seat: undefined, act: [`take_the_lectern:${talk}`], role: 'speaker' } : { ok: false, code: 'link-full', detail: 'full' }));
  assert.deepEqual(await joinSteps(no.ask, { activity: talk, place: 'speaker' }, no.end), { ok: false, code: 'link-full', detail: 'full', joined: false, note: `not joined: the hall lecture (${talk}) is as it was` });
  // leave <id>: the command line, then its plan and its one form.
  assert.deepEqual(requestOf(['leave', talk]).req, { op: 'join', activity: talk, leave: true });
  assert.equal(requestOf(['leave']).refused, 'leave-usage');
  assert.deepEqual(requestOf(['join', talk, 'speaker']).req, { op: 'join', activity: talk, place: 'speaker' });
  const out = recorder((r) => (r.op === 'join' ? { ok: true, thing: talk, word: 'hall lecture', role: 'speaker', form: 'step_down', act: [`step_down:${talk}`] } : { ok: true, phase: 'done' }));
  assert.deepEqual(await joinSteps(out.ask, { activity: talk, leave: true }, out.end), { ok: true, left: talk, role: 'speaker', next: 'you are free: `look`' });
  assert.deepEqual(out.asked, [{ op: 'join', step: 'plan', activity: talk, leave: true }, { op: 'act', acts: [`step_down:${talk}`] }]);
  // Three listeners leaving at once: the world holds the thing for one act at a time (`thing-reserved`); asked again.
  let held = 2;
  const busy = recorder((r) => (r.op === 'join' ? { ok: true, thing: talk, word: 'hall lecture', role: 'listener', form: 'leave', act: [`leave:${talk}`] }
    : held-- > 0 ? { ok: false, code: 'thing-reserved', detail: 'held' } : { ok: true, phase: 'done' }));
  assert.equal((await joinSteps(busy.ask, { activity: talk, leave: true }, busy.end, { sleep: async () => {} })).left, talk);
  assert.equal(busy.asked.filter((r) => r.op === 'act').length, 3);
});

// #5795: the world refuses a sit whose way another body stands in (`place-way-taken`, P4e), as the stage 3 hall did
// for the first listener: Bo, still standing where it arrived, was in the way of the seat nearest Ada.
test('#5795: four Souls join the lecture one after another and each gets its own seat, one seat\'s way taken by a Soul standing by it', async () => {
  const slotOf = (name) => Object.keys(BENCH.slots).indexOf(name) + 1;
  const world = (stands) => {
    const seated = [];
    const rows = () => hall({ 'eden:listener': seated.map(([w]) => w) }, seated);
    // the act of `who` sitting in `seat` (`<bench>/<slot>`): refused while a Soul `stands` in its way, else seated
    const sit = (who, seat) => {
      const [bench, slot] = seat.split('/'), by = stands(seat, seated);
      if (seated.some(([, b, s]) => b === bench && s === slotOf(slot))) return { ok: false, code: 'place-taken', detail: 'taken' };
      if (by && by !== who) return { ok: false, code: 'place-way-taken', detail: `audience: ${by} stands in the way; ask again once it has moved, or ask it to move` };
      seated.push([who, bench, slotOf(slot)]);
      return { ok: true, phase: 'done' };
    };
    const join = (who, ids) => joinSteps(async (r) => {
      const all = rows(), p = joinPlan(all, r, roleCtx(all, who, ids));
      return p.code ? p : { ok: true, ...p };
    }, { activity: talk }, async (r) => sit(who, r.acts.find((a) => a.startsWith('seat=')).slice(5)));
    return { join, seated };
  };
  // Bo stands in the way of the first seat anyone tries until Bo itself sits
  let first = null;
  const { join: joinHall, seated } = world((seat, all) => (all.some(([w]) => w === bo) ? null : (first ??= seat) === seat ? bo : null));
  const answers = [];
  for (const [who, ids] of [[ada, [id(102), ada]], [bo, [id(103), bo]], [cy, [id(104), cy]], [me, mine]]) answers.push(await joinHall(who, ids));
  for (const a of answers) assert.equal(a.ok, true, JSON.stringify(a));
  assert.equal(new Set(answers.map((a) => a.seat)).size, 4, 'four different seats');
  assert.deepEqual(seated.map(([w]) => w), [ada, bo, cy, me], 'each sat in turn');
  assert.deepEqual(answers[0].passed_over, [{ seat: first, code: 'place-way-taken', detail: `audience: ${bo} stands in the way; ask again once it has moved, or ask it to move` }]);
  assert.notEqual(answers[0].seat, first, 'Ada sat in the next free seat');
  // Every free seat's way taken: the world's refusal, each seat passed over named, and the one next step.
  const blocked = world(() => cy);
  const none = await blocked.join(ada, [id(102), ada]);
  assert.equal(none.ok, false);
  assert.equal(none.code, 'place-way-taken');
  assert.equal(none.passed_over.length, 4, 'each free seat tried once');
  assert.match(none.note, new RegExp(`the way to each free seat is taken \\(4 passed over\\): \`wait\` until they move, then \`join ${talk}\``));
  assert.deepEqual(blocked.seated, []);
});

test('#5673 review: beds, posters and swings near are not offered; activities and crews stay first, the talk after them', () => {
  const BED = entryAt('rest/bed.json'), POSTER = entryAt('posters/poster.json'), SWINGS = entryAt('play/swings.json');
  const all = { ...kinds, ...rk, [BED.kind]: BED, [POSTER.kind]: POSTER, [SWINGS.kind]: SWINGS };
  for (const e of [BED, POSTER, SWINGS]) assert.deepEqual(rolesOf(e), [], `${e.kind} is not a talk`);
  assert.equal(rolesOf(LECTURE).length, 2);
  const [bed, poster, swings, eve] = [43, 44, 45, 46].map(id);
  const rows = hall();
  for (const [k, r] of [
    [bed, { id: bed, name: 'bed', kind: BED.kind, parent: ground, pos: [6e6, 0, 1e6] }],
    [poster, { id: poster, name: 'poster', kind: POSTER.kind, parent: ground, pos: [7e6, 0, 0] }],
    [swings, { id: swings, name: 'swings', kind: SWINGS.kind, parent: ground, pos: [5e6, 0, -1e6] }],
    body(46, 'Eve', 14, 0),
    [crew, withGoal({ id: crew, name: 'carry 10', kind: 'mars:carry_activity', parent: ground, started: false, members: [{ role: 'mars:front', body: ada, soul: id(102) }] }, { bay, slot: 1 })],
    [dance, { id: dance, name: 'dance', kind: `${DANCE}_activity`, parent: ground, started: true, members: [{ role: 'eden:lead', body: eve, soul: id(146) }] }],
  ]) rows.set(k, r);
  const entry = (r) => (r ? all[r.entry ?? r.kind] : null);
  const ctx = { served, kinds: all, mine, me, metres: metresOf(rows), entryOf: entry, at: placer(rows, (k) => rows.get(k)?.slot ?? null, entry) };
  const lines = toJoinLines(openNear(rows, ctx), [], { nameOf: (k) => rows.get(k)?.name ?? k });
  assert.equal(lines.length, 3, lines.join('\n'));
  assert.match(lines[0], new RegExp(`carry crew .*\\(${crew}, 6 m`));
  assert.match(lines[1], new RegExp(`Eve's dance-together \\(${dance}, 8 m`));
  assert.match(lines[2], new RegExp(`^the hall lecture \\(${talk}`));
  assert.ok(!lines.some((l) => /bed|poster|swings/.test(l)), 'no bed, poster or swings line');
  assert.equal(joinPlan(rows, { activity: bed }, ctx).code, 'activity-missing', 'join is for activities and talks only');
});

// #5430: a thing whose open role stands on the thing's own named places (a dance floor: one DJ at the deck, dancers on
// its floor), no seat near. Each own place is a slot of the thing; a node in it has its 1-based index. #5883: the
// dancers' one slot holds 120, each its own place on the floor (E16), so it is free while fewer than 120 stand in it.
test('#5430: a role on the thing\'s own named standing places is offered; join takes a free one of its own, never another role\'s', async () => {
  const FLOOR = entryAt('together/dance_floor.json'), fk = { [FLOOR.kind]: FLOOR };
  assert.deepEqual(rolesOf(FLOOR).map((r) => [r.role, r.enter, r.exit, r.own, r.seat, r.slots?.length]),
    [['dj', 'play_the_deck', 'stop_playing', null, null, 1], ['dancer', 'join_the_dance', 'leave_the_dance', 'spot', null, 1]]);
  const floor = id(50), dancers = Array.from({ length: 120 }, (_, k) => id(200 + k));
  const at = (linked = {}, standing = []) => {
    const rows = rowsOf([[floor, Object.defineProperty({ id: floor, name: 'dance-floor', kind: FLOOR.kind, parent: ground, pos: [0, 0, 4e6] }, 'linked', { value: linked })]]);
    for (const [who, slot] of standing) {
      if (!rows.has(who)) rows.set(who, { id: who, name: `d${slot}`, kind: 'souls:body', soul: `${who}s`, parent: ground, pos: [0, 0, 4e6] });
      Object.defineProperty(rows.get(who), 'slot', { value: slot }).parent = floor;
    }
    return rows;
  };
  const fe = (r) => (r ? fk[r.entry ?? r.kind] : null);
  const ctx = (rows) => ({ served, kinds: fk, mine, me, metres: metresOf(rows), entryOf: fe, at: placer(rows, (k) => rows.get(k)?.slot ?? null, fe) });
  const empty = at(), nameOf = (k) => empty.get(k)?.name ?? k;
  const [line] = toJoinLines(openNear(empty, ctx(empty)), [], { nameOf });
  assert.match(line, new RegExp(`^the dance floor \\(${floor}, [0-9.]+ m\\) has free places: dj, dancer \\(120\\)\\.`));
  assert.equal(commandIn(line), `join ${floor}`, 'the plain join takes a dancer\'s place');
  // Nobody at the deck yet: a plain join takes a place on the floor, never the deck (the DJ's place).
  const onFloor = [`join_the_dance:${floor}`, 'spot=on_the_floor'];
  assert.deepEqual(joinPlan(empty, { activity: floor }, ctx(empty)),
    { thing: floor, word: 'dance floor', role: 'dancer', place: 'dancer', form: 'join_the_dance', act: onFloor });
  // #5873: the DJ's form takes the deck itself, no slot argument, so a bare act never lands on a dancer's place
  assert.deepEqual(joinPlan(empty, { activity: floor, place: 'dj' }, ctx(empty)).act, [`play_the_deck:${floor}`]);
  // Ada at the deck (slot 1) and Bo on the floor (slot 2): the next dancer takes the floor too; 119 places are free.
  const busy = at({ 'eden:dj': [ada], 'eden:dancer': [bo] }, [[ada, 1], [bo, 2]]);
  assert.deepEqual(joinPlan(busy, { activity: floor }, ctx(busy)).act, onFloor);
  assert.match(toJoinLines(openNear(busy, ctx(busy)), [], { nameOf: (k) => busy.get(k)?.name ?? k })[0], /, dj Ada\) has free places: dancer \(119\)\./);
  // 119 on the floor: one place left. 120: refused by name; a plain join never takes the DJ's place.
  const most = at({}, dancers.slice(1).map((d) => [d, 2]));
  assert.deepEqual(joinPlan(most, { activity: floor }, ctx(most)).act, onFloor);
  const full = at({}, dancers.map((d) => [d, 2]));
  assert.equal(joinPlan(full, { activity: floor }, ctx(full)).code, 'seats-full');
  assert.equal(joinPlan(full, { activity: floor, place: 'dancer' }, ctx(full)).code, 'role-taken');
  // #5873: a join refused place-taken (the floor filled while this Soul walked) plans once more without it, and with no
  // other place of the dancer's answers that the dancer's places are taken.
  const planned = (skip = []) => joinPlan(empty, { activity: floor, skip }, ctx(empty));
  assert.equal(planned(['on_the_floor']).code, 'role-taken');
  const lost = recorder((r) => (r.op === 'join' ? (planned(r.skip).act ? { ok: true, ...planned(r.skip) } : planned(r.skip)) : { ok: false, code: 'place-taken', detail: 'full' }));
  assert.equal((await joinSteps(lost.ask, { activity: floor }, lost.end)).code, 'role-taken');
  assert.deepEqual(lost.asked.filter((r) => r.op === 'act').map((r) => r.acts[1]), ['spot=on_the_floor']);
});

// #5883: a role's seats come from the activity's room or place, at any distance, never from the room next door;
// outdoors only, the role's radius (12 m), and only seats outdoors too.
test('#5883: a lecture in a large hall fills the hall\'s seats beyond 12 m and never takes a seat in the room next door', () => {
  const [floorId, hallRoom, side, far, near, sideBench, pavilion, out1, out2] = [60, 61, 62, 63, 64, 65, 66, 67, 68].map(id);
  const box = (x0, z0, x1, z1) => [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
  const room = (rid, name, parent, outline) => [rid, Object.defineProperty({ id: rid, name, kind: 'eden:room', parent, pos: [0, 0, 0] }, 'outline', { value: outline })];
  const bench = (bid, name, parent, x, z) => [bid, { id: bid, name, kind: BENCH.kind, parent, pos: [x * 1e6, 0, z * 1e6] }];
  const lecture = (parent, x, z, linked) => [talk, Object.defineProperty({ id: talk, name: 'presentation-lectern', kind: LECTURE.kind, parent, pos: [x * 1e6, 0, z * 1e6] }, 'linked', { value: linked })];
  const sit = (rows, seated) => { for (const [who, b, slot] of seated) Object.defineProperty(rows.get(who), 'slot', { value: slot }).parent = b; return rows; };
  // One floor, two rooms: a hall 40 m deep (x -10..10 m, z 0..40 m) and a small room beside it (x 10..16 m), the wall
  // between them at x 10 m. The lecture stands in the hall at (8, 4); the side room's bench is 4 m from it, the hall's
  // back bench 22 m.
  const building = (linked = {}, seated = [], more = []) => sit(rowsOf([
    [floorId, { id: floorId, name: 'hall floor', kind: 'eden:floor', parent: ground, pos: [0, 0, 0] }],
    room(hallRoom, 'great hall', floorId, box(-10_000, 0, 10_000, 40_000)),
    room(side, 'side room', floorId, box(10_000, 0, 16_000, 6_000)),
    lecture(floorId, 8, 4, linked),
    bench(far, 'hall back bench', floorId, 8, 26),
    bench(sideBench, 'side room bench', floorId, 12, 4),
    ...more,
  ]), seated);
  const rows = building();
  assert.equal(spaceOf(rows, talk), hallRoom, 'the lecture is in the hall, found by the hall\'s outline on its floor');
  assert.equal(spaceOf(rows, sideBench), side);
  const plan = joinPlan(rows, { activity: talk }, roleCtx(rows));
  assert.equal(plan.role, 'listener');
  assert.match(plan.seat, new RegExp(`^${far}/`), 'the hall\'s bench 22 m away, not the side room\'s 4 m away');
  // The hall's two seats held: full, though the room next door has two free seats within 12 m.
  const full = building({ 'eden:listener': [ada, bo] }, [[ada, far, 1], [bo, far, 2]]);
  assert.equal(joinPlan(full, { activity: talk }, roleCtx(full)).code, 'seats-full');
  // A hall with a front bench too: nearest first, the back one still the hall's.
  const two = building({}, [], [bench(near, 'hall front bench', floorId, 6, 8)]);
  assert.match(joinPlan(two, { activity: talk }, roleCtx(two)).seat, new RegExp(`^${near}/`), 'nearest first in the hall');
  assert.match(joinPlan(two, { activity: talk, skip: [`${near}/left`, `${near}/right`] }, roleCtx(two)).seat, new RegExp(`^${far}/`));
  // Outdoors (on the open ground): the radius, and only seats outdoors. A bench 8 m off counts; one 15 m off does not,
  // nor one in a pavilion 3 m off.
  const open = (seated = []) => sit(rowsOf([
    room(pavilion, 'pavilion', ground, box(-3_000, 2_000, 3_000, 6_000)),
    lecture(ground, 0, 0, seated.length ? { 'eden:listener': seated.map(([w]) => w) } : {}),
    bench(out1, 'field bench', ground, 0, -8),
    bench(out2, 'far field bench', ground, 0, -15),
    bench(sideBench, 'pavilion bench', pavilion, 0, 3),
  ]), seated);
  assert.equal(spaceOf(open(), talk), null, 'on the open ground');
  assert.match(joinPlan(open(), { activity: talk }, roleCtx(open())).seat, new RegExp(`^${out1}/`));
  const fullOut = open([[ada, out1, 1], [bo, out1, 2]]);
  assert.equal(joinPlan(fullOut, { activity: talk }, roleCtx(fullOut)).code, 'seats-full', 'neither the far field bench nor the pavilion\'s');
});

// #6090: several presenters (the hall panel, #6092): `look` names each holder of a role held by several and who has the
// floor, read from the entry's own `roles.now.floor`; a plain `join` or `any` takes only an `optional` role, never
// the `replaceable` moderator, and its refusal names the commands that do. Nothing here names a kind.
test('#6090: look names every speaker and who has the floor; a plain join never takes the moderator\'s place', () => {
  const PANEL = entryAt('hall/panel.json');
  assert.equal(floorLink(PANEL), 'floor', 'the panel\'s floor is a link of its own');
  assert.equal(floorLink(LECTURE), null, 'the lecture\'s floor is its speaker role: its lines read as before');
  assert.deepEqual(rolesOf(PANEL).map((r) => [r.role, r.need, r.enter, r.exit]),
    [['speaker', 'required', 'take_a_place', 'step_down'], ['listener', 'optional', 'attend', 'leave'], ['moderator', 'replaceable', 'moderate', 'stop_moderating']],
    'the floor is not a role: no join takes it');
  const panel = id(70);
  // speakers stand at the panel's own places (`[body, 1-based slot]`), others sit on the benches (`[body, bench, slot]`)
  const panelOf = (entry, linked = {}, standing = [], seated = []) => {
    const pk = { [entry.kind]: entry, [BENCH.kind]: BENCH }, pe = (r) => (r ? pk[r.entry ?? r.kind] : null);
    const rows = rowsOf([
      [panel, Object.defineProperty({ id: panel, name: 'panel', kind: entry.kind, parent: ground, pos: [0, 0, 4e6] }, 'linked', { value: linked })],
      [benchL, { id: benchL, name: 'audience-left', kind: BENCH.kind, parent: ground, pos: [-1.4e6, 0, 0] }],
      [benchR, { id: benchR, name: 'audience-right', kind: BENCH.kind, parent: ground, pos: [1.4e6, 0, 0] }],
    ]);
    for (const [who, slot] of standing) Object.defineProperty(rows.get(who), 'slot', { value: slot }).parent = panel;
    for (const [who, bench, slot] of seated) Object.defineProperty(rows.get(who), 'slot', { value: slot }).parent = bench;
    const ctx = (as = me, ids = mine) => ({ served, kinds: pk, mine: ids, me: as, metres: metresOf(rows), entryOf: pe, at: placer(rows, (k) => rows.get(k)?.slot ?? null, pe) });
    return { rows, ctx, nameOf: (k) => rows.get(k)?.name ?? k };
  };
  const lineOf = ({ rows, ctx, nameOf }, c = ctx()) => toJoinLines(openNear(rows, c), [], { nameOf })[0];
  const stays = `Joining walks you to your place and you stay until you send \`leave ${panel}\``;

  // 2.3: nobody holds the floor: the line says it is open; the plain join comes last (the strangers' policy runs it)
  const empty = panelOf(PANEL);
  const open = lineOf(empty);
  assert.equal(open, `the hall panel (${panel}, 7.2 m, the floor is open) has free places: speaker (4), listener (4), moderator. ${stays}: \`join ${panel} speaker\` or \`join ${panel} moderator\` or \`join ${panel}\``);
  assert.equal(commandIn(open), `join ${panel}`);
  assert.equal(joinPlan(empty.rows, { activity: panel }, empty.ctx()).role, 'listener');
  assert.deepEqual(joinPlan(empty.rows, { activity: panel, place: 'moderator' }, empty.ctx()),
    { thing: panel, word: 'hall panel', role: 'moderator', place: 'moderator', form: 'moderate', act: [`moderate:${panel}`, `seat=${benchR}/right`], seat: `${benchR}/right` });

  // 2.1, 2.3: two speakers at their own places, Bo with the floor, Cy moderating, Frame listening
  const linked = { 'eden:speaker': [ada, bo], 'eden:floor': [bo], 'eden:moderator': [cy], 'eden:listener': [frame] };
  const two = panelOf(PANEL, linked, [[ada, 1], [bo, 2]], [[cy, benchL, 1], [frame, benchL, 2]]);
  assert.equal(lineOf(two), `the hall panel (${panel}, 7.2 m, speakers Ada and Bo, moderator Cy, Bo has the floor) has free places: speaker (2), listener (2). ${stays}: \`join ${panel} speaker\` or \`join ${panel}\``);
  assert.deepEqual(joinPlan(two.rows, { activity: panel, place: 'speaker' }, two.ctx()).act, [`take_a_place:${panel}`, 'place=place_3'], 'a third speaker gets the next free place');
  // each speaker's own line says who has the floor
  assert.equal(lineOf(two, two.ctx(bo, [id(103), bo])), `you are the speaker at the hall panel (${panel}), you have the floor: stay as long as you like; to go: \`leave ${panel}\``);
  assert.equal(lineOf(two, two.ctx(ada, [id(102), ada])), `you are the speaker at the hall panel (${panel}), Bo has the floor: stay as long as you like; to go: \`leave ${panel}\``);
  // four speakers: the place is refused naming each of them
  const four = panelOf(PANEL, { 'eden:speaker': [ada, bo, cy, frame2] }, [[ada, 1], [bo, 2], [cy, 3], [frame2, 4]]);
  assert.match(lineOf(four), new RegExp(`, speakers Ada, Bo, Cy and rack frame 2, the floor is open\\) has free places: listener \\(4\\), moderator\\.`));
  assert.match(joinPlan(four.rows, { activity: panel, place: 'speaker' }, four.ctx()).detail, /^speaker by Ada, Bo, Cy, rack frame 2;/);

  // 2.2: the same panel with its moderator listed first and two seats for listeners (no kind named: any entry so made):
  // a plain join or any takes a listener's seat, never the moderator's, and with the listeners full it names the
  // commands that join the others
  const MOD_FIRST = structuredClone(PANEL), { moderator: mod, ...rest } = MOD_FIRST.links;
  MOD_FIRST.links = { moderator: mod, ...rest, listener: { ...rest.listener, most: 2 } };
  const firstFree = panelOf(MOD_FIRST);
  for (const place of [undefined, 'any']) assert.equal(joinPlan(firstFree.rows, { activity: panel, place }, firstFree.ctx()).role, 'listener', `${place ?? 'plain'}: a listener`);
  const heard = panelOf(MOD_FIRST, { 'eden:listener': [ada, bo] }, [], [[ada, benchL, 1], [bo, benchL, 2]]);
  const refused = { code: 'seats-full', detail: `the listener places at the hall panel (${panel}) are full; a plain join never takes the moderator or speaker place; free: moderator, speaker (4): \`join ${panel} moderator\` or \`join ${panel} speaker\`` };
  for (const place of [undefined, 'any']) assert.deepEqual(joinPlan(heard.rows, { activity: panel, place }, heard.ctx()), refused);
  assert.equal(joinPlan(heard.rows, { activity: panel, place: 'moderator' }, heard.ctx()).form, 'moderate', 'asked by name, the moderator\'s form');
  assert.equal(lineOf(heard).match(/`join [^`]*`/g).join(), `\`join ${panel} moderator\`,\`join ${panel} speaker\``, 'no plain join on the line');
});
