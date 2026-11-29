import test from 'node:test';
import assert from 'node:assert/strict';
import { madeSince, archiveWorld, archiveMadeSince, allArchived } from './made-worlds.mjs';

/** A page whose evaluate answers the archive and list asks in turn, as the directory would. */
const fakePage = (answers, listed) => {
  const asked = [];
  return { asked, evaluate: async (fn, arg) => {
    if (arg === undefined) return { status: 200, body: { worlds: listed.map((name) => ({ name })) } };
    asked.push(arg);
    const a = answers.shift();
    return a;
  } };
};

test('madeSince is the worlds seen now that were not seen before', () => {
  assert.deepEqual(madeSince(['eden', 'a'], ['eden', 'a', 'fd-god-a', 'walk-0152']), ['fd-god-a', 'walk-0152']);
  assert.deepEqual(madeSince(['eden'], ['eden']), []);
});

test('archiveWorld asks again while the world is stopping, and returns the last answer', async () => {
  const page = fakePage(['pending', 'pending', 'archived'], []);
  assert.equal(await archiveWorld(page, 'walk-0152', { everyMs: 1 }), 'archived');
  assert.deepEqual(page.asked, ['walk-0152', 'walk-0152', 'walk-0152']);
  assert.equal(await archiveWorld(fakePage(['pending', 'pending'], []), 'w', { everyMs: 1, waitMs: 0 }), 'pending', 'bounded');
});

test('archiveMadeSince archives only the new worlds; a refusal stays visible', async () => {
  const page = fakePage(['archived', 'not-the-creator'], ['eden', 'fd-god-a', 'someone-else']);
  const rows = await archiveMadeSince(page, ['eden']);
  assert.deepEqual(rows, [{ world: 'fd-god-a', answer: 'archived' }, { world: 'someone-else', answer: 'not-the-creator' }]);
  assert.equal(allArchived(rows), true);
  assert.equal(allArchived([{ world: 'w', answer: 'pending' }]), false);
  assert.equal(allArchived([{ world: 'w', answer: 'archive-unavailable' }]), false);
});
