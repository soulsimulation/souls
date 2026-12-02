import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { rolesOf, roleLine, talkShaped } from '../../../v2/client/src/together/join.mjs';
import { CASES } from './cases.mjs';
import { commandFrom, lineFor, metresTo, sceneOf } from './join-once.mjs';

const entryOf = (c) => JSON.parse(readFileSync(join(REPO_ROOT, c.entry), 'utf8'));

test('#5381: the meal is joined as #5676 joins a talk: the cook by name at the pot, a diner by a plain join, each left by its own form', () => {
  const entry = entryOf(CASES.meal);
  assert.equal(talkShaped(entry), true, 'the client offers it unchanged');
  assert.deepEqual(rolesOf(entry), [
    { role: 'cook', most: 1, need: 'required', enter: 'take_the_pot', exit: 'step_away_from_the_pot', seat: null, own: 'place' },
    { role: 'diner', most: 12, need: 'optional', enter: 'sit_down_to_eat', exit: 'leave_the_table', seat: 'seat', own: null },
  ]);
});

test('#5381: each seat takes its one command from the line its look gives; a plain join never takes the cook', () => {
  const roles = rolesOf(entryOf(CASES.meal)).map((r) => ({ ...r, held: [], free: r.role === 'cook' ? 1 : 4 }));
  const line = roleLine({ id: 'n1', word: 'shared meal', roles, mine: null, m: 3.2 }, { nameOf: (k) => k });
  assert.equal(lineFor({ to_join: ['a dance (n9, 8 m)', line] }, 'n1'), line);
  assert.equal(commandFrom(line, 'cook'), 'join n1 cook');
  assert.equal(commandFrom(line), 'join n1');
  const full = roleLine({ id: 'n1', word: 'shared meal', roles: roles.map((r) => (r.role === 'cook' ? { ...r, held: ['b1'], free: 0 } : r)), mine: null, m: 3.2 }, { nameOf: () => 'Cook' });
  assert.equal(commandFrom(full, 'cook'), null, 'a taken cook has no command');
  assert.equal(commandFrom(full), 'join n1');
});

test('#5381: the meal world is the core kit\'s benches and the meal drawn from its own entry, and nothing else', () => {
  const { template, map, entry } = sceneOf(CASES.meal);
  const ops = template.batches[0].ops;
  assert.deepEqual(ops.filter((o) => o.op === 'define').map((o) => o.def.name), ['core-shared_meal']);
  assert.deepEqual(ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/shared_meal@1', 'core/bench@1', 'core/bench@1']);
  assert.deepEqual(map.rows.map((r) => r.def).sort(), ['core/bench@1', 'core/shared_meal@1']);
  assert.equal(map.rows.find((r) => r.def === 'core/shared_meal@1').entry, entry.kind);
});

test('#5382: the party is joined the same way: the host by name at the cake, a guest by a plain join, each left by its own form', () => {
  const entry = entryOf(CASES.party);
  assert.equal(talkShaped(entry), true, 'the client offers it unchanged');
  assert.deepEqual(rolesOf(entry), [
    { role: 'host', most: 1, need: 'required', enter: 'host_the_party', exit: 'stop_hosting', seat: null, own: 'place' },
    { role: 'guest', most: 12, need: 'optional', enter: 'join_the_party', exit: 'leave_the_party', seat: 'seat', own: null },
  ]);
  const { template } = sceneOf(CASES.party);
  assert.deepEqual(template.batches[0].ops.filter((o) => o.op === 'place').map((o) => o.def), ['core/party@1', 'core/bench@1', 'core/bench@1']);
});

test('#5381: how far a thing is, read from look\'s here list', () => {
  assert.equal(metresTo({ here: ['bench-west (n2, 1.3 m)', 'meal-table (n1, 5.4 m)'] }, 'n1'), 5.4);
  assert.equal(metresTo({ here: ['meal-table (n10, 5.4 m)'] }, 'n1'), null);
});
