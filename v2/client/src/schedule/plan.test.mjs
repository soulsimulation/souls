// K28 (#6079): plans run with no model turn between steps, across a restart of the client, a step never sent twice.
// The runner (`plan-run.mjs`) with the daemon's parts as plain functions: a clock, a send that numbers as the daemon
// does, and the wake queue as a list. The daemon test runs one on a real local world.

import { strict as assert } from 'node:assert';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { newPlan, parseStep, stateOf } from './plan.mjs';
import { planRunner } from './plan-run.mjs';
import { filterAnswer, filterChanged, parseFilter } from './filter.mjs';

const dir = mkdtempSync(join(tmpdir(), 'souls-plan-'));
after(() => rmSync(dir, { recursive: true, force: true }));
let files = 0;
const settle = () => new Promise((r) => setImmediate(r));

/** A client: its numbers (as on disk), the intents it sent, and the items it handed. `world` holds what survives a restart. */
function client(file, world, { found = null } = {}) {
  const c = { now: world.now, items: [], sent: world.sent, paused: false, found };
  c.runner = planRunner(file, 's_me', {
    now: () => world.now,
    paused: () => c.paused,
    check: async (acts) => ({ keep: acts.filter((a) => !a.startsWith('bad:')).map((a) => ({ verb: a })), dropped: acts.filter((a) => a.startsWith('bad:')).map((a) => ({ reason: `${a} is not here` })) }),
    send: (keep) => {
      world.numbers.sequence++;
      if (world.online) { world.numbers.sent = world.numbers.sequence; world.numbers.unanswered.push(world.numbers.sequence); }
      world.sent.push({ sequence: world.numbers.sequence, verbs: keep.map((k) => k.verb) });
      return { sequence: world.numbers.sequence };
    },
    numbers: () => world.numbers,
    achieved: (a) => a === 1 || a === 4,
    worldDeadline: () => null,
    filter: () => c.found,
    handBack: (item) => c.items.push(item),
    log: () => {},
  });
  return c;
}
const freshWorld = () => ({ now: Date.parse('2026-12-05T12:00:00Z'), sent: [], online: true, numbers: { sequence: 10, sent: 10, unanswered: [] } });
const answer = (c, world, sequence, kind = 1, reason) => {
  world.numbers.unanswered = world.numbers.unanswered.filter((s) => s !== sequence);
  c.runner.answered({ sequence, answer: kind, ...(reason ? { reason } : {}) });
};

test('steps parse in one line each; a bad one is refused by name, with its number', () => {
  assert.deepEqual(parseStep('act walk:cafe sit:bench'), { kind: 'act', acts: ['walk:cafe', 'sit:bench'], text: 'act walk:cafe sit:bench' });
  assert.equal(parseStep('wait 10m').ms, 600_000);
  assert.equal(parseStep('wait until 2026-12-05T20:00:00Z').at, Date.parse('2026-12-05T20:00:00Z'));
  assert.equal(parseStep('wait until world 20:00').world, '20:00');
  const ev = parseStep('wait for {"event":"souls:said","toMe":true} within 30m');
  assert.deepEqual([ev.event.event, ev.limitMs], [['souls:said'], 1_800_000]);
  const f = parseStep('wait until {"find":"chair","near":"library","within":20}');
  assert.deepEqual([f.filter.find, f.limitMs], ['chair', 3_600_000]);
  assert.equal(parseStep('wake "the talk starts: listen, then decide"').note, 'the talk starts: listen, then decide');
  assert.throws(() => newPlan(['act walk:cafe', 'jump'], 0), { code: 'plan-step-unknown', message: /step 2/ });
  assert.throws(() => newPlan(Array(21).fill('wait 1s'), 0), { code: 'plan-steps' });
  assert.throws(() => parseStep('wait until {"find":"chair","kind":"x"}'), { code: 'filter-find-or-kind' });
});

test('a five-step plan runs across a client restart with no model turn between steps, and no step goes twice', async () => {
  const file = join(dir, `p${files++}.json`), world = freshWorld();
  let c = client(file, world);
  c.runner.op({ do: 'set', steps: ['act walk:cafe', 'wait 30s', 'act sit:chair sit:bench', 'wait until {"find":"talk","near":"me","within":20}', 'wake "the talk starts: listen"'] });
  await settle();
  assert.deepEqual(world.sent.map((s) => s.verbs), [['walk:cafe']]);
  answer(c, world, 11, 3); // accepted: still walking
  answer(c, world, 11, 1); // arrived
  await settle();
  assert.equal(c.runner.plan.step, 1, 'on the wait, with no turn');
  assert.equal(c.items.length, 0);

  // The client stops during the wait and starts again after its end: the time is taken as reached.
  world.now += 45_000;
  c = client(file, world);
  c.runner.resume();
  await c.runner.tick();
  assert.deepEqual(world.sent.map((s) => s.verbs), [['walk:cafe'], ['sit:chair', 'sit:bench']]);
  assert.equal(stateOf(c.runner.plan).done[1].lateMs, 15_000, 'it says how late');

  // Restarted again while the sit is going: the step marked sent is waited for, not sent again.
  c = client(file, world);
  c.runner.resume();
  await c.runner.tick();
  assert.equal(world.sent.length, 2);
  answer(c, world, 12, 1);
  await settle();
  assert.equal(c.runner.plan.step, 3, 'on the condition');
  await c.runner.tick();
  assert.equal(c.runner.plan.step, 3, 'the filter finds nothing yet');
  c.found = { ids: ['n-9'], names: ['the talk'] };
  await c.runner.tick();
  assert.equal(c.items.length, 1, 'the wake point is the first hand-back');
  const [item] = c.items;
  assert.equal(item.plan.what, 'wake');
  assert.equal(item.plan.note, 'the talk starts: listen');
  assert.deepEqual(item.plan.done.map((d) => d.step), [1, 2, 3, 4]);
  assert.deepEqual(item.plan.done[3].found, ['the talk']);

  // The turn answers `plan go`: the plan finishes and hands one item.
  c.runner.op({ do: 'go' });
  await settle();
  assert.equal(c.items.length, 2);
  assert.equal(c.items[1].plan.status, 'done');
  assert.equal(c.items[1].plan.what, 'finished');
  assert.equal(world.sent.length, 2, 'two acts, each sent once');
  assert.equal(JSON.parse(readFileSync(file, 'utf8')).status, 'done');
});

test('after a restart, a reserved step that never reached the world goes again; one answered while off is handed back', async () => {
  // Reserved and numbered while offline (held for the next sign-in): never handed to a socket, it goes again.
  let file = join(dir, `p${files++}.json`), world = freshWorld();
  world.online = false;
  let c = client(file, world);
  c.runner.op({ do: 'set', steps: ['act walk:cafe'] });
  await settle();
  assert.equal(world.sent.length, 1);
  world.online = true;
  c = client(file, world);
  c.runner.resume();
  await c.runner.tick();
  assert.equal(world.sent.length, 2, 'sent once to the world: the first never left the client');
  assert.equal(world.numbers.sent, 12);

  // Sent, then answered while the client was off (no answer kept): never guessed.
  file = join(dir, `p${files++}.json`); world = freshWorld();
  c = client(file, world);
  c.runner.op({ do: 'set', steps: ['act walk:cafe', 'wake back'] });
  await settle();
  world.numbers.unanswered = [];
  c = client(file, world);
  c.runner.resume();
  assert.equal(c.items.at(-1).plan.what, 'unconfirmed');
  assert.equal(world.sent.length, 1);
  c.runner.op({ do: 'go', skip: true });
  await settle();
  assert.equal(c.items.at(-1).plan.what, 'wake');
});

test('a refused step pauses the plan and hands it back; plan go sends it again, --skip goes past it', async () => {
  const file = join(dir, `p${files++}.json`), world = freshWorld(), c = client(file, world);
  c.runner.op({ do: 'set', steps: ['act sit:chair', 'act bad:door', 'wait 1s'] });
  await settle();
  answer(c, world, 11, 2, 'resource-held');
  await settle();
  assert.equal(c.items.length, 1);
  assert.deepEqual([c.items[0].plan.what, c.items[0].plan.reason, c.items[0].plan.step], ['refused', 'resource-held', 1]);
  assert.equal(c.runner.plan.status, 'paused');
  c.runner.op({ do: 'go' });
  await settle();
  assert.equal(world.sent.length, 2, 'sent again on the turn\'s word, never by itself');
  answer(c, world, 12, 1);
  await settle();
  // The local check drops every act of step 2: handed back, nothing sent.
  assert.equal(c.items.at(-1).plan.what, 'refused');
  assert.equal(c.items.at(-1).plan.reason, 'stopped-locally');
  assert.equal(world.sent.length, 2);
  c.runner.op({ do: 'go', skip: true });
  await settle();
  world.now += 2000;
  await c.runner.tick();
  assert.equal(c.items.at(-1).plan.what, 'finished');
  assert.deepEqual(c.items.at(-1).plan.done.map((d) => d.skipped ?? false), [false, true, false]);
});

test('the owner\'s message and the agent\'s own act pause it; plan stop ends it; automation pause sends nothing', async () => {
  const file = join(dir, `p${files++}.json`), world = freshWorld(), c = client(file, world);
  c.paused = true;
  c.runner.op({ do: 'set', steps: ['act walk:cafe', 'act sit:chair'] });
  await settle();
  assert.equal(world.sent.length, 0, 'paused: no step is sent');
  c.paused = false;
  await c.runner.tick();
  assert.equal(world.sent.length, 1);
  c.runner.owner();
  assert.equal(c.items.at(-1).plan.what, 'owner');
  answer(c, world, 11, 1); // the act under way is left to end
  await settle();
  assert.equal(world.sent.length, 1, 'no new step once the owner wrote');
  c.runner.op({ do: 'go' });
  await settle();
  assert.equal(world.sent.length, 2);
  const said = c.runner.hand();
  assert.equal(said.what, 'agent');
  assert.match(said.say, /paused by your own act/);
  assert.equal(c.items.length, 1, 'the agent\'s own act hands nothing back: it is in its turn');
  assert.equal(c.runner.op({ do: 'stop' }).plan.status, 'stopped');
  assert.throws(() => c.runner.op({ do: 'go' }), { code: 'plan-none' });
});

test('nothing sits silently: an act with no final receipt and a wait past its limit are handed back', async () => {
  const file = join(dir, `p${files++}.json`), world = freshWorld(), c = client(file, world);
  c.runner.op({ do: 'set', steps: ['act dance:floor', 'wait for {"event":"souls:said","toMe":true} within 5m'] });
  await settle();
  c.runner.answered({ sequence: 11, answer: 3, left_ms: 60_000 }); // the world gives it a minute
  world.now += 60_000 + 599_000;
  await c.runner.tick();
  assert.equal(c.items.length, 0);
  world.now += 2000;
  await c.runner.tick();
  assert.equal(c.items.at(-1).plan.what, 'overdue');
  c.runner.op({ do: 'go' }); // waits again
  answer(c, world, 11, 1);
  await settle();
  c.runner.event({ name: 'souls:said', fields: {}, actor: 's_other', toMe: false, sequence: 1 }); // not to me: no match
  world.now += 301_000;
  await c.runner.tick();
  assert.equal(c.items.at(-1).plan.what, 'overdue');
  c.runner.op({ do: 'go' });
  c.runner.event({ name: 'souls:said', fields: {}, actor: 's_other', toMe: true, sequence: 2 });
  await settle();
  assert.equal(c.items.at(-1).plan.what, 'finished');
});

test('a filter is a catalog question; its wake rule fires when the answer changes, not on the first look', () => {
  const rows = new Map([
    ['g', { id: 'g', name: 'ground', kind: 'eden:ground', parent: null, path: [] }],
    ['lib', { id: 'lib', name: 'library', kind: 'eden:place', parent: 'g', path: ['ground'], pos: [0, 0, 0] }],
    ['c1', { id: 'c1', name: 'reading chair', kind: 'eden:chair', parent: 'g', path: ['ground'], pos: [5_000_000, 0, 0] }],
  ]);
  const f = parseFilter({ find: 'chair' });
  const rule = { filter: f };
  assert.equal(filterChanged(rule, filterAnswer(rows, f)), false, 'the first look records');
  assert.equal(filterChanged(rule, filterAnswer(rows, f)), false);
  // A new copy version: the daemon reads its rows afresh.
  const next = new Map([...rows, ['c2', { id: 'c2', name: 'garden chair', kind: 'eden:chair', parent: 'g', path: ['ground'], pos: [9_000_000, 0, 0] }]]);
  assert.equal(filterChanged(rule, filterAnswer(next, f)), true);
  assert.deepEqual(filterAnswer(next, f).ids, ['c1', 'c2']);
  assert.throws(() => parseFilter({ find: 'chair', near: 3 }), { code: 'filter-near' });
});
