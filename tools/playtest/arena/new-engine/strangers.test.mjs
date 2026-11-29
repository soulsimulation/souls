// The strangers harness (#5269 T1): the one policy's choices from what a client prints, and the judge from the public
// stream's nodes. No world runs here: strangers.mjs is the run.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { commandIn, wordsOf, toJoin, decide, followUp, live, rng, thinkOf, shared, named } from './strangers-policy.mjs';
import { judgeNodes, seatSummary, THINK, CASES } from './strangers.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { join } from 'node:path';

const POLICY_SRC = readFileSync(new URL('./strangers-policy.mjs', import.meta.url), 'utf8');
const code = POLICY_SRC.replace(/\/\*[\s\S]*?\*\//g, '').split('\n').map((l) => l.replace(/^\s*\/\/.*$/, '').replace(/\s\/\/ .*$/, '')).join('\n');

test('T1.2: the policy names no kind, slot, part, activity or other seat in its code', () => {
  for (const word of ['rack', 'beam', 'upright', 'frame', 'bay', 'slot', 'carry', 'part', 'crew', 'grip', 'Ada', 'Bo', 'Cy', 'Di', 'mars', 'eden'])
    assert.ok(!new RegExp(`\\b${word}\\b`, 'i').test(code), `the policy's code names "${word}"`);
});

test('T1.1: the policy shares nothing: it imports only node built-ins, the seat and is-main', () => {
  const imports = [...code.matchAll(/from '([^']+)'/g)].map((m) => m[1]);
  assert.deepEqual(imports.filter((i) => !i.startsWith('node:')).sort(), ['../../../lib/is-main.mjs', './seat.mjs']);
  assert.ok(!/globalThis|process\.env\.[A-Z]/.test(code), 'no process-wide state read or written');
});

test('a printed command: the last quoted span, else the words after the last ": "; advice is not a command', () => {
  assert.equal(commandIn('Ada wants 1 more hand to carry a rack beam to the rack bay, slot beam_low_l: `join 0a1b-3`'), 'join 0a1b-3');
  assert.equal(commandIn('Ada offers you a place in a carry crew holding rack frame 1 (c-9): carry accept Ada'), 'carry accept Ada');
  assert.equal(commandIn({ line: 'x', command: 'join 7-1 front' }), 'join 7-1 front');
  assert.equal(commandIn({ act: 'pick_up 7-1', name: 'pick_up' }), 'act pick_up 7-1');
  assert.equal(commandIn('wait for an accept (`wait` shows joined); then take or lift it (part take c <part> | carry lift c <load>)'), 'wait');
  assert.equal(commandIn('you are at your end: the one who leads offers the crew (carry offer <name>); each other accepts (carry accept <their name>)'), null);
  assert.equal(commandIn('serve each open message: act <act> --for <its id>, or answer it: ack <its id> "<reply>" --close done|failed'), null);
  assert.equal(commandIn('just a sentence with no command.'), null);
  assert.deepEqual(wordsOf('say --to Bo "I can help"'), ['say', '--to', 'Bo', 'I can help']);
});

test('to_join lines: joins first; a wanted step is opened only when it shares the owner\'s words', () => {
  const look = { to_join: ['Ada wants 1 more hand: `join a-1`', 'a frame is wanted in the rack bay: `carry open f-2 --to b-3 upright_a`'] };
  assert.deepEqual(toJoin(look).map((x) => x.joins), [true, false]);
  assert.equal(decide({ look, message: 'Please help build the rack bay.' }).command, 'join a-1');
  const opening = { to_join: ['a frame is wanted in the rack bay: `carry open f-2 --to b-3 upright_a`'] };
  assert.equal(decide({ look: opening, message: 'Please help build the rack bay.' }).command, 'carry open f-2 --to b-3 upright_a');
  assert.equal(decide({ look: opening, message: 'Go and sit by the pond.' }).command, 'wait');
  assert.equal(decide({ look: opening, message: null }).command, 'wait');
  assert.equal(decide({ look: {}, message: 'Please help build the rack bay.' }).why, 'look lists nothing to join');
  assert.equal(decide({ look, pending: { command: 'carry leave c-1', from: 'next' } }).command, 'carry leave c-1');
  assert.equal(decide({ look, message: 'x', refused: new Set(['join a-1']) }).command, 'wait');
  assert.ok(shared('help build the rack bay', 'beams wanted in the bay') >= 1);
  // #5377: the deck bay wants "a rack upright 12ft": rack and bay, never in a row, so it is not the owner's rack bay
  const deck = 'deck-bay (d-1, 20 m) slot upright_a wants a rack upright 12ft, 2 hands: `carry open f-9 --to d-1 upright_a`';
  assert.equal(named('Please help build the rack bay.', deck), 0);
  assert.equal(named('Please help build the rack bay.', 'rack-bay (b-3, 21 m) slot upright_a wants a rack upright'), 2);
  assert.equal(decide({ look: { to_join: [deck] }, message: 'Please help build the rack bay.' }).command, 'wait');
  assert.equal(decide({ look: { to_join: [deck, ...opening.to_join] }, message: 'Please help build the rack bay.' }).command, 'carry open f-2 --to b-3 upright_a');
});

test('#5377: a goal look lists past look\'s budget is read, and a place it can fill is the next turn\'s command', async () => {
  const msg = 'Please help build the rack bay.';
  const lines = ['shade-site (s-1, 21 m): 0 of 5 places filled, 0 being brought, 2 more can be filled now: `look s-1`',
    'bent_a of shade-site: a timber bent, 2 hands, a loose one 18 m away (t-1): `carry open t-1 --to s-1 bent_a`',
    'rack-bay (b-3, 22 m): 2 of 6 places filled, 0 being brought, 4 more can be filled now: `look b-3`'];
  assert.deepEqual(decide({ look: { to_join: lines }, message: msg }), { command: 'look b-3', why: 'read the owner\'s goal', line: lines[2] });
  assert.equal(decide({ look: { to_join: lines.slice(0, 2) }, message: msg }).command, 'wait', 'another assembly\'s look is not read');
  let clock = 0;
  const sent = [];
  const answers = {
    pending: { ok: true, open: [{ id: 'm1', text: msg }] },
    look: { ok: true, to_join: lines },
    'look b-3': { ok: true, places: [], can_fill: ['beam_low_l of rack-bay: a rack beam, 2 hands, a loose one 3 m away (p-4): `carry open p-4 --to b-3 beam_low_l`'] },
  };
  const cli = async (...w) => { sent.push(w.join(' ')); return answers[w.join(' ')] ?? { ok: true }; };
  const rows = [];
  await live({ cli, think: [2, 3], untilMs: 9_000, now: () => clock, nap: async (ms) => { clock += ms; }, note: (r) => rows.push(r) });
  assert.deepEqual(sent.slice(2, 5), ['look', 'look b-3', 'carry open p-4 --to b-3 beam_low_l']);
  assert.equal(rows.filter((r) => r.turn > 0)[1].why, 'can_fill');
});

test('after an answer: a refusal\'s try, else a next that is a command', () => {
  assert.deepEqual(followUp({ ok: false, code: 'role-taken', try: 'join a-1 any' }), { command: 'join a-1 any', from: 'try' });
  assert.deepEqual(followUp({ ok: true, phase: 'refused', receipt: { try: { act: 'rise', name: 'rise' } } }), { command: 'act rise', from: 'try' });
  assert.deepEqual(followUp({ ok: true, next: 'you let go: `look` shows the crews near that still want hands' }), { command: 'look', from: 'next' });
  assert.equal(followUp({ ok: true, next: 'wait for an accept (`wait` shows joined); then take it (part take <crew id> <part>)' })?.command, 'wait');
  assert.equal(followUp({ ok: true, next: 'when every carrier has arrived, one of you seats it (part put c <bay id> <slot>)' }), null);
  assert.deepEqual(followUp({ ok: true, events: [{ kind: 'joined', next: '`carry to c-1 b-3 upright_a`' }] }), { command: 'carry to c-1 b-3 upright_a', from: 'next' });
});

test('#5377: a refused command whose try went through may be chosen again from a look', async () => {
  let clock = 0;
  const sent = [];
  const take = 'part take c-6 f-1';
  const answers = {
    pending: { ok: true, open: [{ id: 'm1', text: 'Please help build the rack bay.' }] },
    look: { ok: true, to_join: [`your crew (c-6) for upright_b of rack-bay has the 2 hands rack-frame-1 takes and holds nothing yet: take it: \`${take}\``] },
    'act walk:c-6': { ok: true },
  };
  let takes = 0;
  const cli = async (...w) => { const k = w.join(' '); sent.push(k); if (k === take) return ++takes === 1 ? { ok: false, code: 'part.grip-out-of-reach', try: { act: 'walk:c-6' } } : { ok: true }; return answers[k] ?? { ok: true }; };
  await live({ cli, think: [2, 3], untilMs: 12_000, now: () => clock, nap: async (ms) => { clock += ms; }, note: () => {} });
  assert.deepEqual(sent.slice(2, 6), ['look', take, 'act walk:c-6', 'look']);
  assert.equal(sent[6], take, 'taken again once its try went through');
});

test('T1.3: think times are each seat\'s own, uneven, within 2 to 90 s, and repeat by seed', () => {
  for (const [lo, hi] of THINK) assert.ok(lo >= 2 && hi <= 90 && lo < hi);
  assert.ok(new Set(THINK.map((t) => t.join('-'))).size === THINK.length);
  const a = rng(101), b = rng(101), c = rng(102);
  const xs = [0, 1, 2].map(() => thinkOf(a, [2, 90]));
  assert.deepEqual([0, 1, 2].map(() => thinkOf(b, [2, 90])), xs);
  assert.notDeepEqual([0, 1, 2].map(() => thinkOf(c, [2, 90])), xs);
  assert.ok(xs.every((x) => x >= 2 && x <= 90));
});

test('a seat\'s life: join, the owner\'s message, then turns from looks, nexts and tries only', async () => {
  let clock = 0;
  const sent = [];
  const answers = {
    'act life:join --wait': { ok: true },
    pending: { ok: true, open: [{ id: 'm1', text: 'Please help build the rack bay.' }] },
    look: { ok: true, to_join: ['Bo opened a carry (c-1) for the rack bay, front free: `join c-1`'] },
    'join c-1': { ok: false, code: 'role-taken', try: 'join c-1 any' },
    'join c-1 any': { ok: true, next: '`wait`' },
    'wait 30': { ok: true, events: [] },
  };
  const cli = async (...w) => { sent.push(w.join(' ')); return answers[w.join(' ')] ?? { ok: true }; };
  const rows = [];
  await live({ cli, think: [2, 3], untilMs: 40_000, now: () => clock, nap: async (ms) => { clock += ms; }, note: (r) => rows.push(r) });
  assert.deepEqual(sent.slice(0, 7), ['act life:join --wait', 'pending', 'look', 'join c-1', 'join c-1 any', 'wait 30', 'look']);
  assert.equal(rows[1].message, 'Please help build the rack bay.');
  assert.deepEqual(rows.filter((r) => r.turn > 0).slice(0, 3).map((r) => r.why), ['to_join', 'try', 'next']);
});

test('T1.4: the judge reads the goal from the stream\'s nodes: slots filled, crews and what they hold', () => {
  const goal = CASES['rack-bay'].goal;
  const nodes = new Map([
    ['b.1', { id: 'b.1', kind: 'mars:rack_bay@1', parent: 'g.0', slot: null }],
    ['f.1', { id: 'f.1', kind: 'mars:rack_upright@1', parent: 'b.1', slot: 0 }],
    ['c.1', { id: 'c.1', kind: 'souls:carry_activity@1', parent: 'g.0', crewMembers: [{}, {}] }],
    ['m.1', { id: 'm.1', kind: 'mars:rack_beam@1', parent: 'c.1', slot: 0 }],
  ]);
  const j = judgeNodes(nodes, goal);
  assert.deepEqual([j.found, j.filled, j.of, j.held, j.built, j.free, j.pass], [true, 1, 6, 2, false, false, false]);
  assert.deepEqual(j.crews[0].holds, ['mars:rack_beam@1']);
  for (let s = 1; s < 6; s++) nodes.set(`p.${s}`, { id: `p.${s}`, kind: 'mars:rack_beam@1', parent: 'b.1', slot: s });
  nodes.delete('c.1'); nodes.delete('m.1');
  assert.equal(judgeNodes(nodes, goal).pass, true);
  assert.equal(judgeNodes(new Map(), goal).found, false);
});

test('the rack bay case is the template\'s own yard: one bay of six slots, two frames in a stand, four loose beams', () => {
  const { template, map } = CASES['rack-bay'];
  const ops = JSON.parse(readFileSync(join(REPO_ROOT, template), 'utf8')).batches.flatMap((b) => b.ops ?? []);
  const kindOf = Object.fromEntries(JSON.parse(readFileSync(join(REPO_ROOT, map), 'utf8')).rows.filter((r) => r.kind).map((r) => [r.def, r.kind]));
  const kinds = ops.map((o) => kindOf[o.def]).filter(Boolean);
  const count = (k) => kinds.filter((x) => x === k).length;
  assert.deepEqual([count('mars:frame_stand'), count('mars:rack_upright'), count('mars:rack_beam'), count('mars:rack_bay')], [1, 2, 4, 1]);
  const bay = JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/construction/rack_bay.json'), 'utf8'));
  assert.equal(Object.keys(bay.slots).length, CASES['rack-bay'].goal.slots);
});

test('#5412: a seat\'s summary reads each crew\'s ready its client showed', () => {
  const dir = mkdtempSync(join(tmpdir(), 'strangers-ready-'));
  try {
    const wait = { words: ['wait', '30'], answer: { ok: true, events: [{ kind: 'carry', what: 'ready', activity: 'c-1', load: 'rack beam 7', load_id: 'b-7', step: 'part:take' }, { kind: 'carry', what: 'joined' }] } };
    writeFileSync(join(dir, 'commands.jsonl'), [JSON.stringify({ words: ['look'], answer: { ok: true } }), JSON.stringify(wait)].join('\n') + '\n');
    assert.deepEqual(seatSummary(dir).ready, [{ activity: 'c-1', load: 'b-7', step: 'part:take' }]);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
