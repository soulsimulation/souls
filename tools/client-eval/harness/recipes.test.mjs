// K27 (#6078): recipes C and D as the kit runs them, against a scripted `next` (the world run is `kit.mjs run`).
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { makeHarness } from './recipes.mjs';

const exits = () => [
  { code: 3, lines: [] },
  { code: 0, lines: [{ kind: 'mail', id: 'm1', text: 'hi' }] },
  { code: 4, lines: [{ kind: 'stopped', why: 'listening-off' }] },
];

async function drive(recipe) {
  process.env.KIT_RECIPE = recipe;
  process.env.KIT_EVERY = '0s';
  const queue = exits(), ran = [], turns = [];
  const command = async (words) => { ran.push(words.slice(0, 3).join(' ')); return words[0] === 'next' ? queue.shift() : { code: 0, lines: [{ ok: true }] }; };
  const h = await makeHarness({ seat: { soul: 's_w' }, turns, command });
  await h.start();
  for (let k = 0; k < 50 && !h.stopped; k++) await new Promise((ok) => setTimeout(ok, 5));
  delete process.env.KIT_RECIPE;
  delete process.env.KIT_EVERY;
  return { h, ran, turns };
}

test('recipe C: a blocking `next --within`; its exit 3 hands the turn back to the model, so it counts as a turn', async () => {
  const { h, ran, turns } = await drive('C');
  assert.deepEqual(ran, ['next --within 0s', 'next --within 0s', 'ack m1 seen: hi', 'next --within 0s']);
  assert.deepEqual(turns.map((t) => t.closed), [[], ['m1']]);
  assert.equal(h.stopped.code, 4);
});

test('recipe D: a scheduled `next --now`; exit 3 starts no model, exit 0 is a turn that serves', async () => {
  const { h, ran, turns } = await drive('D');
  assert.deepEqual(ran, ['next --now --soul', 'next --now --soul', 'ack m1 seen: hi', 'next --now --soul']);
  assert.deepEqual(turns.map((t) => t.closed), [['m1']]);
  assert.equal(h.stopped.code, 4);
});
