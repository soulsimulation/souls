// #5940: the world page's names for its places (Explore's) are aliases find, query and context match, by the old id
// each imported node keeps; read in the background, and nothing changes without them.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { encode } from '../history/day.mjs';
import { rowsOf } from '../brief/copy.mjs';
import { context, query } from '../daemon/reads.mjs';
import { find } from './find.mjs';
import { contextOf, pageNamesOf, readPageNames, withPageNames } from './page-names.mjs';

const scope = Buffer.from('scope');
const hashOf = (raw) => `1220${createHash('sha256').update(raw).digest('hex')}`;

/** A copy as an import makes it: things under the world, each with its old id in field 1 (no public name: `<kind> <n>`). */
function importedCopy(things) {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return h; };
  const kids = things.map(([origin, kind], i) => put(new Map([[1, [scope, 10 + i]], [2, kind], [3, [scope, 1]], [6, new Map([[1, Buffer.from(origin)]])], [10, []]])));
  const world = put(new Map([[1, [scope, 1]], [2, 'eden:world'], [10, kids.map((h) => Buffer.from(h, 'hex'))]]));
  return { roots: () => JSON.stringify({ 0: world }), record: (h) => held.get(h) };
}

const listing = (pages) => async (url) => {
  const cursor = new URL(url).searchParams.get('cursor') ?? '0';
  const page = pages[Number(cursor)];
  return { ok: true, json: async () => ({ targets: page, nextCursor: Number(cursor) + 1 < pages.length ? String(Number(cursor) + 1) : null }) };
};

test('A1: the listing beside the gateway, read page by page, held by ref', async () => {
  assert.equal(contextOf('wss://soul.example/w/mars-college-2027/v2/ws'), 'https://soul.example/w/mars-college-2027/v1/world/context');
  assert.equal(contextOf('ws://127.0.0.1:9/v2/ws?x=1'), 'http://127.0.0.1:9/v1/world/context');
  const asked = [];
  const get = async (url, init) => { asked.push([url, init.credentials]); return listing([[{ ref: 'e_canopy_w', title: 'West canopy' }], [{ ref: 'e_hall', title: 'Main hall' }, { ref: 'x', title: '' }]])(url); };
  const names = await readPageNames('wss://soul.example/w/m/v2/ws', get);
  assert.deepEqual([...names], [['e_canopy_w', 'West canopy'], ['e_hall', 'Main hall']]);
  assert.deepEqual(asked.map(([, c]) => c), ['omit', 'omit'], 'anonymous: no credentials');
  assert.equal(new URL(asked[1][0]).searchParams.get('cursor'), '1');
});

test('A2, A3: find, query and context match a node by its page name, and say it', () => {
  const rows = rowsOf(importedCopy([['e_canopy_w', 'eden:canopy'], ['e_hall', 'eden:hall'], ['e_scrub', 'eden:place']]));
  const names = new Map([['e_canopy_w', 'West canopy'], ['e_hall', 'Main hall'], ['e_scrub', 'Creosote scrub']]);
  const named = withPageNames(rows, names);
  const hall = [...named.values()].find((r) => r.page === 'Main hall');
  assert.equal(hall.name, 'hall 11', 'its own name stays');
  assert.equal(hall.origin, 'e_hall', 'its hidden old id is kept');
  assert.ok(!('origin' in JSON.parse(JSON.stringify(hall))), 'and never printed');
  const same = new Map([['r', Object.defineProperty({ id: 'r', name: 'creosote-scrub', kind: 'eden:place' }, 'origin', { value: 'e_scrub' })]]);
  assert.equal(withPageNames(same, names), same, 'a page name that only tidies the same words adds nothing');
  const found = find(named, 'west canopy').found[0];
  assert.deepEqual([found.name, found.page], ['canopy 10', 'West canopy']);
  assert.equal(find(named, 'main hall').found[0].page, 'Main hall');
  assert.equal(find(rows, 'main hall').found.length, 0, 'without the page names, nothing matched');
  assert.equal(query(named, [{ find: 'main hall' }]).answers[0].found[0].page, 'Main hall');
  assert.deepEqual(context(named, 'main hall').targets.map((t) => t.page), ['Main hall']);
  assert.equal(withPageNames(rows, names), named, 'kept: the same rows and names give the same Map');
  assert.equal(withPageNames(rows, new Map()), rows);
});

test('A1, A4: read in the background at most every ten minutes; a world with no listing changes nothing and logs once', async () => {
  let t = 0, calls = 0;
  const logs = [];
  const down = pageNamesOf('wss://soul.example/w/m/v2/ws', { get: async () => { calls++; return { ok: false, status: 404 }; }, log: (l) => logs.push(l), now: () => t });
  assert.equal(down.now().size, 0);
  await down.load();
  await down.load();
  assert.deepEqual([calls, down.now().size, logs.length], [1, 0, 1]);
  t += 11 * 60_000;
  await down.load();
  assert.deepEqual([calls, logs.length], [2, 1], 'asked again later, said once');
  const up = pageNamesOf('wss://soul.example/w/m/v2/ws', { get: listing([[{ ref: 'a', title: 'A place' }]]), now: () => t });
  const first = up.load(), second = up.load();
  assert.equal(first, second, 'one read at a time');
  await first;
  assert.equal(up.now().get('a'), 'A place');
});
