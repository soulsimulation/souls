import assert from 'node:assert/strict';
import { test } from 'node:test';
import { apply, effects, outsideProfile, stockList, type Done, type State } from './effects.ts';
import { generate } from './generate.ts';
import { readFileSync } from 'node:fs';
import { effectRefusals, REFUSALS } from './effects-refusals.ts';
import { CASES, caseTimers, loadEffectCases, loadKinds, mismatches, same } from './load.ts';

const kinds = loadKinds();
const cases = loadEffectCases();

// A1, A3 and A4: each case does its acts in order through `effects` and `apply`, with no engine, and checks
// each result and the state after. A2 on every act that is done: applying it again with its receipt changes nothing.
// A case with `world_timers` keeps each node's pending timers as the world does (`caseTimers`, #6372).
for (const [file, c] of cases) {
  test(`${file.slice(CASES.length + 1)}: ${c.name}`, () => {
    let state: State = structuredClone(c.state);
    const timers = caseTimers();
    c.do.forEach((step, k) => {
      const now = step.now_us ?? state.now_us ?? 0;
      if (c.world_timers) {
        const late = timers.overdue(now);
        assert.equal(late, null, `step ${k}: ${late}`);
        assert.equal(kinds[state.nodes[step.act.this]?.kind ?? '']?.forms?.[step.act.form]?.starts === 'timer', !!step.due, `step ${k}: a form a timer starts is a due step, and only such a form`);
      }
      if (step.due) {
        assert.ok(c.world_timers, `step ${k}: due is for a case with world_timers`);
        const missing = timers.fire(step.act.this, step.act.form, now);
        assert.equal(missing, null, `step ${k}: ${missing}`);
      }
      const nodes = c.world_timers ? timers.on(state.nodes) : state.nodes;
      const result = effects({ kinds, act: step.act, state: { ...state, nodes, actor: step.actor ?? state.actor, now_us: now }, receipt: step.receipt, draw: step.draw });
      if (step.expect) assert.deepEqual(mismatches(step.expect, result), [], `step ${k}: ${JSON.stringify(result)}`);
      const once = apply(state, result);
      if (!once.ok) return assert.fail(`step ${k}: ${JSON.stringify(once)}`);
      if (result.verdict !== 'yes') {
        assert.equal('changes' in result, false, `step ${k}: a refusal carries no changes`);
        assert.equal(once.state, state, `step ${k}: a refusal leaves the state as it was`);
        return;
      }
      const twice = apply(once.state, result);
      assert.ok(twice.ok && twice.again, `step ${k}: the receipt is known`);
      assert.deepEqual(twice.ok && twice.state, once.state, `step ${k}: applied twice is applied once`);
      state = once.state;
      if (c.world_timers && 'timers' in result) timers.set(result.timers, step.receipt, now);
    });
    for (const [id, want] of Object.entries(c.pending_after ?? {})) assert.deepEqual(timers.of(id), want, `${id}: pending timers`);
    for (const l of c.lists ?? []) assert.ok(same(stockList(kinds, { ...state, actor: l.actor ?? state.actor }, l.node), l.expect), `${l.node}: ${JSON.stringify(stockList(kinds, state, l.node))}`);
    for (const [id, want] of Object.entries(c.after ?? {})) assert.ok(same(state.nodes[id] ?? null, want), `${id}: ${JSON.stringify(state.nodes[id] ?? null)}`);
  });
}

// The Rust rules apply no effects, so they run the refused steps from cases/effects_refusals.json (#8183): it must be
// what these cases give now.
test('cases/effects_refusals.json is current: `node packages/form-rules/src/effects-refusals.ts` writes it', () => {
  assert.equal(readFileSync(REFUSALS, 'utf8'), effectRefusals(kinds));
});

const steps = cases.flatMap(([, c]) => c.do.map((s) => ({ kind: c.state.nodes[s.act.this]?.kind, ...s })));

test('A1: fill a kettle, pour into a cup, take a cup from a shelf and sign up on a sheet each have their changes and events', () => {
  for (const [kind, form] of [['test:kettle', 'fill'], ['test:kettle', 'pour'], ['test:cup', 'take'], ['test:sheet', 'sign_up']]) {
    const done = steps.filter((s) => s.kind === kind && s.act.form === form && s.expect?.verdict === 'yes');
    assert.ok(done.some((s) => Array.isArray(s.expect!.changes) && Array.isArray(s.expect!.events)), `${kind} ${form}`);
  }
});

test('A3: a pour that would overflow is refused by the rules (a need, no_room)', () => {
  const refused = steps.filter((s) => s.kind === 'test:kettle' && s.act.form === 'pour' && s.expect?.reason === 'no_room');
  assert.ok(refused.length > 0);
  for (const s of refused) assert.equal(typeof s.expect!.need, 'number', 'refused by a need, before any effect is worked out');
});

test('A4: every form of the published kettle, bench and lecture is done in a case, with its changes', () => {
  for (const kind of ['eden:kettle', 'eden:bench', 'eden:lecture']) {
    for (const form of Object.keys(kinds[kind].forms ?? {})) {
      assert.ok(steps.some((s) => s.kind === kind && s.act.form === form && s.expect?.verdict === 'yes' && Array.isArray(s.expect.changes)), `${kind} ${form}`);
    }
  }
});

test('A2 over 1,000 generated acts: never throws, and whatever is done applies once per receipt', () => {
  let done = 0;
  for (const [k, input] of generate(kinds, 1000, 2844).entries()) {
    const result = effects({ kinds, act: input.act, state: input.state, receipt: `g${k}` });
    if (result.verdict !== 'yes') continue;
    done++;
    const once = apply(input.state, result);
    assert.ok(once.ok, JSON.stringify(once));
    const twice = apply(once.ok ? once.state : input.state, result);
    assert.ok(twice.ok && twice.again);
    assert.deepEqual(twice.ok && twice.state, once.ok && once.state);
  }
  assert.ok(done > 0, 'some generated acts are done');
});

test('amounts that do not sum to zero are refused, and a batch applies whole or not at all', () => {
  const state: State = { actor: 'b1', nodes: { k1: { kind: 'test:kettle', fields: { water_g: 10 } }, c1: { kind: 'test:cup' } } };
  const result = (changes: Done['changes']): Done => ({ verdict: 'yes', receipt: 'x', actor: 'b1', changes, events: [{ event: 'poured', node: 'k1', changes: [0, 1] }], timers: [] });
  const out = { change: 'set', node: 'k1', field: 'water_g', n: 1, to: 5, by: -5 } as const;
  assert.deepEqual(apply(state, result([out, { change: 'set', node: 'c1', field: 'water_g', n: 1, to: 6, by: 6 }])), { ok: false, reason: 'amounts_do_not_balance', change: 0 });
  assert.deepEqual(apply(state, result([out, { change: 'set', node: 'gone', field: 'water_g', n: 1, to: 5, by: 5 }])), { ok: false, reason: 'no_such_node', change: 1 });
  assert.deepEqual(state.nodes.k1.fields, { water_g: 10 }, 'the first change of a refused batch is not applied');
});

const board: State = { actor: 'b1', nodes: { room: { loose: ['b1', 'd1', 'a1'] }, d1: { kind: 'test:dartboard' }, a1: { kind: 'test:dart' }, b1: { hands: { left: null, right: 'a1' } } } };
const throwAt = { this: 'd1', form: 'throw', args: {} };

test('SA-F13 A1: every row of a dartboard is reached by some draw, and a draw below the total always lands on a row', () => {
  const seen = new Set<string>();
  for (let r = 0; r < 10; r++) {
    const done = effects({ kinds, act: throwAt, state: board, receipt: `d${r}`, draw: [r] });
    assert.equal(done.verdict, 'yes');
    if ('events' in done) seen.add(done.events[0].outcome!);
  }
  assert.deepEqual([...seen].sort(), ['bull', 'miss', 'single']);
});

test('SA-F13 A2: with no draw the answer is unknown and lists every outcome, and it changes nothing', () => {
  const answer = effects({ kinds, act: throwAt, state: board, receipt: 'u1' });
  assert.equal(answer.verdict, 'unknown');
  assert.deepEqual('could_be' in answer && answer.could_be.map((o) => o.outcome), ['miss', 'single', 'bull']);
  assert.ok(!('changes' in answer));
  const kept = apply(board, answer);
  assert.ok(kept.ok && kept.state === board);
});

test('SA-F13: a weight is a whole number or one whole-number field, and nothing else', () => {
  const entry = (weight: unknown) => ({ ...kinds['test:die'], state: { face: { n: 1, type: 'int', default: 1, audience: 'public' }, label: { n: 2, type: 'text', default: null, audience: 'public' } }, forms: { roll: { ...kinds['test:die'].forms!.roll, effects: [{ change: 'draw', outcomes: [{ name: 'a', weight, event: 'test:a', set: [] }] }] } } });
  const state: State = { actor: 'b1', nodes: { room: { loose: ['b1'] }, x1: { kind: 'test:die' }, b1: { hands: { right: 'x1' } } } };
  const roll = (weight: unknown) => effects({ kinds: { ...kinds, 'test:die': entry(weight) as never }, act: { this: 'x1', form: 'roll', args: {} }, state, receipt: 'w', draw: [0] });
  for (const bad of [-1, 0, 1.5, '3', { field: 'label' }, { field: 'nope' }, { field: 'face', plus: 1 }, null]) assert.equal(roll(bad).verdict, 'no', JSON.stringify(bad));
  assert.equal(roll({ field: 'face' }).verdict, 'yes');
});

// Every result, done step by step: the hand-written cases' acts and 1,000 generated ones.
function results(): Done[] {
  const out: Done[] = [];
  for (const [, c] of cases) {
    let state: State = structuredClone(c.state);
    for (const step of c.do) {
      const result = effects({ kinds, act: step.act, state: { ...state, actor: step.actor ?? state.actor, now_us: step.now_us ?? state.now_us }, receipt: step.receipt });
      const once = apply(state, result);
      if (result.verdict === 'yes' && 'changes' in result && once.ok) (out.push(result), (state = once.state));
    }
  }
  for (const [k, input] of generate(kinds, 1000, 2844).entries()) {
    const result = effects({ kinds, act: input.act, state: input.state, receipt: `g${k}` });
    if (result.verdict === 'yes' && 'changes' in result) out.push(result);
  }
  return out;
}

test('#6372: a timer effect with keep_pending keeps a pending timer, sets one when none is pending, and refuses any other value', () => {
  const entry = { ...kinds['eden:planter'], forms: { ...kinds['eden:planter'].forms, water: { ...kinds['eden:planter'].forms!.water, needs: [], effects: [{ change: 'timer', form: 'sprout', after_us: 5, keep_pending: true, event: 'due' }] } } };
  const act = { this: 'p1', form: 'water', args: {} };
  const state = (timers: { id: string; form: string; due_us: number }[]): State => ({ actor: 'b1', now_us: 0, nodes: { room: { loose: ['b1', 'p1'] }, p1: { kind: 'eden:planter', timers }, b1: { hands: { left: null, right: null } } } });
  const run = (e: unknown, timers: { id: string; form: string; due_us: number }[]) => effects({ kinds: { ...kinds, 'eden:planter': e as never }, act, state: state(timers), receipt: 'k' });
  const kept = run(entry, [{ id: 't1', form: 'sprout', due_us: 9 }]);
  assert.ok(kept.verdict === 'yes' && 'timers' in kept, JSON.stringify(kept));
  assert.deepEqual(kept.timers, [], 'kept: none set');
  assert.equal(kept.events.length, 1, 'its event still written');
  const set = run(entry, [{ id: 't1', form: 'leaf', due_us: 9 }]);
  assert.ok(set.verdict === 'yes' && 'timers' in set);
  assert.deepEqual(set.timers, [{ node: 'p1', form: 'sprout', after_us: 5, event: 0 }], 'none of that form pending: one set');
  for (const bad of [false, 1, null, 'true']) {
    const e = { ...entry, forms: { ...entry.forms, water: { ...entry.forms.water, effects: [{ ...entry.forms.water.effects[0], keep_pending: bad }] } } };
    const r = run(e, []);
    assert.equal(r.verdict, 'no', JSON.stringify(bad));
    assert.deepEqual('detail' in r && r.detail, { what: 'malformed_timer' }, JSON.stringify(bad));
  }
});

test('T0 values: every change, event and timer of every result is inside Engine v2\'s encoding profile', () => {
  const all = results();
  assert.ok(all.some((r) => r.changes.some((c) => c.change === 'set' && typeof c.to === 'number' && c.n === 29 && c.field === 'heating')), 'a flag is set');
  for (const r of all) {
    for (const [what, list] of [['change', r.changes], ['event', r.events], ['timer', r.timers]] as const) {
      list.forEach((item, k) => assert.equal(outsideProfile(item), null, `${r.receipt} ${what} ${k}: ${JSON.stringify(item)}`));
    }
  }
});

test('T0 values: a value outside the profile is refused by name, and apply refuses it', () => {
  for (const [value, refused] of [[true, 'simple'], [false, 'simple'], [undefined, 'simple'], [null, 'null'], [0.5, 'float'], [2 ** 53, 'unsafe-integer'], ['two words', 'text-not-name'], ['é', 'text-not-name']] as const) {
    assert.deepEqual(outsideProfile({ to: value }), { at: '/to', refused }, String(value));
  }
  assert.equal(outsideProfile({ to: { text: 't_ethics' }, by: -5, n: 9007199254740991, big: 2n ** 63n }), null);
  const state: State = { actor: 'b1', nodes: { k1: { kind: 'eden:kettle', fields: { heating: 0 } } } };
  const result: Done = { verdict: 'yes', receipt: 'x', actor: 'b1', changes: [{ change: 'set', node: 'k1', field: 'heating', n: 29, to: true }], events: [], timers: [] };
  assert.deepEqual(apply(state, result), { ok: false, reason: 'simple', change: 0, at: '/to' });
  assert.deepEqual(apply(state, { ...result, changes: [], events: [{ event: 'eden:on', node: 'k1', changes: [], extra: null } as never] }), { ok: false, reason: 'null', event: 0, at: '/extra' });
});

test('T0 values: a missing text argument is left out, and a set without a value clears the field', () => {
  const state: State = { actor: 'b1', nodes: { room: { loose: ['b1', 'l1'] }, l1: { kind: 'eden:lecture', fields: { topic: { text: 't_old' } } }, b1: { hands: {} } } };
  const result = effects({ kinds, act: { this: 'l1', form: 'begin', args: {} }, state, receipt: 'r1' });
  assert.equal(result.verdict, 'yes');
  const set = (result as Done).changes[1];
  assert.deepEqual(set, { change: 'set', node: 'l1', field: 'topic', n: 29 });
  const after = apply(state, result);
  assert.ok(after.ok);
  assert.deepEqual(after.ok && after.state.nodes.l1.fields, { running: 1 });
});

test('event names are namespace:name, the declaring kind\'s namespace before the name the entry writes', () => {
  for (const r of results()) for (const e of r.events) assert.match(e.event, /^[a-z0-9_]+:[a-z0-9_]+$/, e.event);
});

test('#8854: between two card tables no card is lost and neither can be emptied: what a leave has no room for stays in the hand', () => {
  let state = { actor: 'b1', nodes: { room: { loose: ['a', 'b', 'b1'] }, a: { kind: 'eden:card_table' }, b: { kind: 'eden:card_table' }, b1: { hands: { left: null, right: null } } } } as unknown as State;
  const count = (id: string, field: string, or: number) => (state.nodes[id].fields?.[field] as number | undefined) ?? or;
  const hands = () => Object.keys(state.nodes).filter((id) => state.nodes[id].kind === 'eden:table_hand').sort();
  const all = () => ['a', 'b'].reduce((n, t) => n + count(t, 'cards', 52) + count(t, 'pile', 0), 0) + hands().reduce((n, h) => n + count(h, 'cards', 0), 0);
  let n = 0;
  const act = (t: string, form: string, args?: Record<string, unknown>) => {
    const result = effects({ kinds, act: { this: t, form, ...(args ? { args } : {}) }, state, receipt: `two${n++}` });
    assert.equal(result.verdict, 'yes', `${form} at ${t}: ${JSON.stringify(result)}`);
    const done = apply(state, result);
    assert.ok(done.ok);
    state = done.state;
    assert.equal(all(), 104, `after ${form} at ${t}`);
  };
  // putting a hand down on the ground and picking it up are the body's own acts, not the table's
  const held = () => state.nodes.b1.hands as Record<string, string | null>;
  const loose = () => (state.nodes.room as unknown as { loose: string[] }).loose;
  for (let trip = 0; trip < 10; trip++) {
    act('b', 'sit_in', { seat: 'south' });
    const side = Object.keys(held()).find((k) => held()[k])!, down = held()[side]!;
    held()[side] = null;
    loose().push(down);
    act('b', 'leave');
    held()[Object.keys(held()).find((k) => !held()[k])!] = down;
    loose().splice(loose().indexOf(down), 1);
    act('a', 'sit_in', { seat: 'south' });
    act('a', 'leave');
    assert.deepEqual([count('a', 'cards', 52), count('b', 'cards', 52), hands().length], [52, 47, 1], `trip ${trip}`);
  }
  act('b', 'give_back');
  assert.deepEqual([count('a', 'cards', 52), count('b', 'cards', 52), hands().length], [52, 52, 0], 'all of it can be given back');
});
