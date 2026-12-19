// The new-engine playtest world and seats (0.135 P1): the parts that need no running world. The world itself is run by
// smoke.mjs (`node tools/playtest/arena/new-engine/smoke.mjs`).
import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { addresses, runArgs, stockFor, stopWorld, WORLD } from './world.mjs';
import { lastJson, pairArgs, seatEnv } from './seat.mjs';
import { noOldServer } from './smoke.mjs';
import { frontDoor, genesisFor, templateName, withRoute, bindCanonicalAppearance, canonicalAppearanceNamed, localCreate, pinnedClient } from './old-page.mjs';
import { existsSync, lstatSync, mkdtempSync, readFileSync, rmSync, mkdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

test("a scene's own genesis, or a template with things added, is the run's own template for both sides", () => {
  const dir = mkdtempSync(join(tmpdir(), 'genesis-'));
  try {
    assert.equal(genesisFor({ template: 'worlds/templates/hello-hamlet.json', dir }).templatesDir, null, 'a committed template is used as it is');
    const g = genesisFor({ template: 'worlds/templates/hello-hamlet.json', add: [{ op: 'place', def: 'core:bench' }], dir });
    assert.equal(g.name, 'hello-hamlet'); assert.equal(g.templatesDir, join(dir, 'templates'));
    assert.deepEqual(JSON.parse(readFileSync(g.template, 'utf8')).batches.at(-1).ops, [{ op: 'place', def: 'core:bench' }]);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test("stopping a world removes its short socket link, never what it points to", async () => {
  const dir = mkdtempSync(join(tmpdir(), 'souls-link-')), world = join(dir, 'world'), link = join(dir, 'w');
  try {
    mkdirSync(world); writeFileSync(join(world, 'kept'), 'x'); symlinkSync(world, link);
    assert.ok(lstatSync(link).isSymbolicLink());
    await stopWorld({ pid: null, link });
    assert.equal(existsSync(link), false, 'the link is gone');
    assert.equal(readFileSync(join(world, 'kept'), 'utf8'), 'x', 'the world folder is untouched');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('run.sh is given its port, folder and facts, and its programs are where its header says', () => {
  assert.deepEqual(runArgs({ dir: '/x/world', port: 7400, facts: '/x/g.facts.json' }), ['--port', '7400', '--dir', '/x/world', '--facts', '/x/g.facts.json']);
  assert.deepEqual(runArgs({ dir: '/x/world', port: 7400 }), ['--port', '7400', '--dir', '/x/world']);
  // #8011: Eden is seeded with its stock, as a release seeds it, so its books carry their titles and first pages
  assert.equal(stockFor('worlds/templates/eden-2026.json', '/r'), '/r/content/worlds/eden/stock.json');
  assert.equal(stockFor('worlds/templates/other.json', '/r'), null);
  assert.deepEqual(runArgs({ dir: '/x/world', port: 7400, facts: '/x/g.facts.json', stock: '/r/stock.json' }), ['--port', '7400', '--dir', '/x/world', '--facts', '/x/g.facts.json', '--stock', '/r/stock.json']);
  assert.ok(existsSync(stockFor('worlds/templates/eden-2026.json')), 'Eden\'s stock is where stockFor says');
  const a = addresses(7400);
  assert.equal(a.page, `http://127.0.0.1:7400/w/${WORLD}/`);
  assert.equal(a.directory, 'http://127.0.0.1:7401');
  assert.equal(a.gateway, 'ws://127.0.0.1:7402/v2/ws');
});

test('a seat pairs as the e2e test pairs, with only the client in its environment', () => {
  const world = { ...addresses(7400), world: WORLD };
  assert.deepEqual(pairArgs(world, 'alder'), ['--directory', 'http://127.0.0.1:7401', '--world', 'dev', '--gateway', 'ws://127.0.0.1:7402/v2/ws',
    '--device', 'playtest machine', '--label', 'alder', '--advert', 'http://127.0.0.1:7400/w/dev/views/world.json']);
  const env = seatEnv('/h/.souls', '/pkg');
  assert.equal(env.SOULS_HOME, '/h/.souls');
  assert.equal(env.BRAIN_MODE, 'fake');
  assert.ok(!Object.keys(env).some((k) => /KEY|TOKEN|ANTHROPIC|OPENAI/.test(k)), 'no model key reaches a seat');
});

test('a command answer is its last JSON line', () => {
  assert.deepEqual(lastJson('{"step":"approve"}\n{"ok":true,"soul":"s1"}\n'), { ok: true, soul: 's1' });
  assert.deepEqual(lastJson('{"ok":true}\nnot json\n'), { ok: true });
  assert.equal(lastJson('nothing'), null);
});

test('the run is refused when the old server or launcher is among its programs', () => {
  assert.equal(noOldServer(['/b/worldd serve --dir /w', 'caddy run']), true);
  assert.equal(noOldServer(['node apps/server/src/main.ts']), false);
  assert.equal(noOldServer(['node tools/world-launcher/launcher.mjs --port 1']), false);
});

test("the old page: the production front door with this run's addresses, and the template's world routed like run.sh's", () => {
  const front = 'https://soul.game {\n reverse_proxy localhost:@@PRODUCTION_PORT@@\n reverse_proxy localhost:7310\n reverse_proxy localhost:7320\n reverse_proxy localhost:7330\n root /usr/local/lib/souls/web\n root /var/lib/souls-routes/slugs\n}';
  const c = frontDoor(front, { base: 'http://127.0.0.1:9000', launcher: 9001, directory: '127.0.0.1:7801', origin: '127.0.0.1:7803', web: '/web', slugs: '/slugs', caddyDir: '/caddy' });
  assert.ok(c.includes('http://127.0.0.1:9000 {') && c.includes('127.0.0.1:9001') && c.includes('127.0.0.1:7801') && c.includes('root /web') && c.includes('root /slugs'));
  assert.ok(!/soul\.game|@@PRODUCTION_PORT@@|localhost:73[123]0|\/usr\/local|\/var\/lib/.test(c), 'no production address is left');
  const routes = { schema: 'souls/world-routes/1', worlds: { dev: { gateway: 'http://127.0.0.1:7802', stream: '/s/w/dev/x/', history: '/s/w/dev/history/', canonical: true } } };
  // the slug's own name in its stream's path (the page's world name, the one an agent pairs with); dev stays routed
  const routed = withRoute(routes, 'my-hello-hamlet').worlds;
  assert.deepEqual(routed['my-hello-hamlet'], { gateway: 'http://127.0.0.1:7802', stream: '/s/w/my-hello-hamlet/x/', history: '/s/w/my-hello-hamlet/history/', canonical: false });
  assert.deepEqual(routed.dev, routes.worlds.dev);
  assert.ok(frontDoor('root * /srv/sim-worlds/production/apps/web/dist', { base: 'http://127.0.0.1:9000', launcher: 1, directory: 'd', origin: 'o', web: '/web', slugs: '/s', caddyDir: '/c' }).endsWith('apps/web/dist'), '/pair from this checkout\'s build');
  assert.equal(templateName('worlds/templates/hello-hamlet.json'), 'hello-hamlet');
});

test("a cast's and a battery's old words in the new client's, and what the stream says back", async () => {
  const { newWords, placePathOf, mailboxSoul } = await import('./director.mjs');
  const { placeIds, receiptsOf, kindName } = await import('./battery.mjs');
  assert.deepEqual(newWords(['act', 'walk to the pond hall', '--wait', '100']), ['act', '?the pond hall', '--wait']);
  assert.deepEqual(newWords(['act', 'walk:lab-presentation-hall', '--wait', '60']), ['act', '?lab-presentation-hall', '--wait']);
  assert.deepEqual(newWords(['act', '{{prev.found[0].act}}']), ['act', '!{{prev.found[0].id}}', '--wait'], 'the found thing\'s own offer, waited for');
  assert.deepEqual(newWords(['act', 'walk:pond']), ['act', '?pond', '--wait'], 'an act waits for the world\'s verdict');
  const { offerOf } = await import('./director.mjs');
  const seat = (offers) => ({ cli: async (...w) => (w[0] === 'inspect' ? { offers } : null) });
  assert.equal(await offerOf(seat([{ name: 'walk', act: 'walk:t-1' }, { name: 'sit', act: 'sit:t-1' }]), 't-1'), 'sit:t-1');
  assert.equal(await offerOf(seat([{ name: 'walk', act: 'walk:t-1' }]), 't-1'), 't-1', 'a thing that offers only a walk is walked to');
  assert.deepEqual(newWords(['say', 'Hello']), ['say', 'Hello']);
  // #6639: sitting where it stands is the body's own sit_down; a plan is its acts in turn; a walk to a point has no form
  assert.deepEqual(newWords(['act', 'sit-ground:here']), ['act', 'sit_down', '--wait']);
  assert.deepEqual(newWords(['plan', '["walk:eden-windmill","sit-ground:here"]', '--for', '{id}']), { steps: [['act', '?eden-windmill', '--wait'], ['act', 'sit_down', '--wait']] });
  assert.match(newWords(['act', 'walk-to:1,2']).skip, /walk-to/);
  assert.match(newWords(['plan', '["walk-to:1,2"]']).skip, /walk-to/);
  const { postureOf } = await import('./director.mjs');
  assert.deepEqual([postureOf({ slot: 2 }), postureOf({ slot: null, fields: { 28: 'souls:sit' } }), postureOf({ slot: null, fields: { 28: 'souls:stand' } }), postureOf({ slot: null })], ['seated', 'seated', 'standing', 'standing']);
  assert.equal(mailboxSoul('s_ab12-0'), 'soul-ab12-0');
  const nodes = new Map([['b.0', { id: 'b.0', parent: 'f.45' }], ['f.45', { id: 'f.45', parent: 'h.44' }], ['h.44', { id: 'h.44', parent: 'g.1', placeName: 'lab-pond-hall' }], ['g.1', { id: 'g.1', parent: null }]]);
  assert.deepEqual(placePathOf(nodes, 'b.0'), ['lab-pond-hall']);
  assert.deepEqual(placeIds(['lab-pond-hall']), ['g-lab-pond-hall']);
  assert.equal(kindName('eden:bench@1220ab'), 'core-bench');
  const r = receiptsOf([{ at: 5, words: ['act', 't-1', '--wait'], answer: { phase: 'done', receipt: { verbs: ['dev:sit'], target: 't-1' } } }, { at: 1, words: ['act', 'x'], answer: { receipt: { verbs: ['dev:walk'] } } }], 2);
  assert.deepEqual(r.map((x) => [x.capability, x.phase]), [['sit:t-1', 'completed']]);
});

test("whatson-interest: a notice board in the genesis, and a notice's interest read from the stream's links", async () => {
  const { placeBoard } = await import('./battery.mjs');
  const { calendarKind } = await import('./director.mjs');
  const { linksOf } = await import('../../observer/new-engine/stream.mjs');
  const facts = placeBoard({ kinds: [], things: [] }, { name: 'the green notice board', at: [4, 3], yaw: 90 });
  assert.equal(facts.kinds[0].name, 'eden:notice_board', 'the board is of the notice board entry\'s kind');
  assert.deepEqual(facts.things[0].pose, [4000, 0, 3000, 90000]);
  assert.equal(facts.things[0].name, 'the green notice board');
  assert.equal(placeBoard(facts, { at: [0, 0] }).kinds.length, 1, 'one kind row for any number of boards');
  const scope = Uint8Array.from([0xab, 0x12]), audience = new Map([[1, 1]]);
  const record = new Map([[1, [scope, 5]], [2, 'eden:calendar_entry@1220'], [9, [[2, 'eden:poster@1', [scope, 2], audience], [3, 'eden:interested@1', [Uint8Array.from([0xcd]), 0], audience], 'not a link']]]);
  assert.deepEqual(linksOf(record), [{ type: 'eden:poster', end: 'ab12-2' }, { type: 'eden:interested', end: 'cd-0' }]);
  assert.deepEqual(linksOf(new Map([[1, [scope, 1]]])), [], 'a record with no links');
  assert.ok(calendarKind('eden:calendar_entry@1220ab') && !calendarKind('eden:notice_board@1'));
});


test('canonical appearance binds only the ordinary boot world without changing other bindings', t => {
 const scratch=new URL('../../../../.local/appearance-binding-',import.meta.url);mkdirSync(new URL('../../../../.local/',import.meta.url),{recursive:true});
 const dir=mkdtempSync(scratch);t.after(()=>rmSync(dir,{recursive:true,force:true}));const file=join(dir,'binding.json');
 const original={worlds:[{canonicalSlug:'meal',oldWorldId:'meal-1'},{canonicalSlug:'other',oldWorldId:'other-1'}]};writeFileSync(file,JSON.stringify(original));
 const appearance={file:join(dir,'public.json'),sha256:'a'.repeat(64),world:'meal',stream:'/s/meal/'};
 assert.equal(canonicalAppearanceNamed('{"v2Stream":"/s/meal/"}',appearance),false,'old stream config alone is not ready');
 const descriptor={url:`/w/meal/v2/appearance/${appearance.sha256}.json`,sha256:appearance.sha256,world:'meal',stream:'/s/meal/'};
 assert.equal(canonicalAppearanceNamed(JSON.stringify({v2Appearance:descriptor}),appearance),true);assert.equal(canonicalAppearanceNamed(JSON.stringify({v2Appearance:{...descriptor,stream:'/s/stale/'}}),appearance),false);
 bindCanonicalAppearance(file,'meal',appearance);const bound=JSON.parse(readFileSync(file,'utf8'));assert.deepEqual(bound.worlds[0].appearance,appearance);assert.deepEqual(bound.worlds[1],original.worlds[1]);
 assert.throws(()=>bindCanonicalAppearance(file,'other',appearance),/appearance-binding/);assert.throws(()=>bindCanonicalAppearance(file,'absent',appearance),/appearance-binding/);
});

test("#6639: a place's kind from the world's facts, and a body's place in the world from its frames", async () => {
  const { placeKindsOf } = await import('./battery.mjs');
  const { worldAt } = await import('./director.mjs');
  const facts = { kinds: [{ ref: 'core-windmill@1', name: 'core:windmill' }, { ref: 'core-pavilion@3', name: 'core:pavilion' }],
    things: [{ name: 'eden-windmill', ref: 'core-windmill@1' }, { name: 'eden-bandstand', def: 'core-pavilion@3' }, { ref: 'core-pavilion@3' }],
    places: [{ name: 'place-field', kind: 'zone' }, { name: 'land-west-lake', kind: 'lake' }] };
  const kinds = placeKindsOf(facts);
  assert.equal(kinds.get('g-eden-windmill'), 'mill', 'the battery calls a windmill a mill, as the old catalog did');
  assert.equal(kinds.get('g-eden-bandstand'), 'pavilion');
  assert.equal(kinds.get('g-land-west-lake'), 'lake');
  assert.equal(kinds.size, 4, 'a nameless thing is no place');
  const Q = 2 ** 30, half = Math.SQRT1_2 * Q;   // a quarter turn about +y
  const nodes = new Map([['b.0', { pos: [1e6, 0, 0], rot: [Q, 0, 0, 0], parent: 'r.1' }], ['r.1', { pos: [10e6, 0, 20e6], rot: [half, 0, half, 0], parent: null }]]);
  assert.deepEqual(worldAt(nodes, 'b.0').map((v) => Math.round(v * 1000) / 1000), [10, 0, 19]);
  const seated = new Map([['b.0', { pos: [0, 0, 0], parent: 's.2', slot: 1 }], ['s.2', { pos: [5e6, 0, 5e6], parent: null, slots: [[1, 500, 400, 0]] }]]);
  assert.deepEqual(worldAt(seated, 'b.0'), [5.5, 0.4, 5], 'a slot adds its point');
  assert.equal(worldAt(new Map([['b.0', { pos: [0, 0, 0], parent: 'gone.1' }]]), 'b.0'), null, 'a frame out of view');
});

test('#6639: a live run on the new engine stops before its paid cap and records what it spent', async () => {
  const { runBatteryV2 } = await import('./battery.mjs');
  const out = mkdtempSync(join(tmpdir(), 'v2-cap-'));
  try {
    const battery = { battery: 't', world: 'eden-2026', items: ['a', 'b', 'c', 'd'].map((id) => ({ id, instruction: id, check: { card: 'done' } })) };
    const seatCfg = { adapter: 'claude-headless', model: 'haiku', turnModule: 'stand-in' };
    await assert.rejects(runBatteryV2({ battery, seatCfg, genesis: 'g', out }), /--max-usd/, 'a live seat needs a cap');
    const ran = [];
    // each episode's one turn reserves the first-turn worst case from the cap and costs $0.30
    const episode = async ({ item, cap }) => {
      const h = cap.reserve('wren'); ran.push(item.id);
      if (!h.ok) return { item: item.id, succeeded: false, budgetRefused: h.reason, skipped: [], seat: { costUsd: 0, cliCalls: {} }, refusals: {} };
      cap.settle(h, 0.3);
      return { item: item.id, succeeded: true, why: 'ok', skipped: [], seat: { modelTurns: 1, costUsd: 0.3, cliCalls: {} }, refusals: {} };
    };
    const { result } = await runBatteryV2({ battery, seatCfg, genesis: 'g', out, maxUsd: 1, episode });
    assert.deepEqual(ran, ['a', 'b'], 'the third episode is not started: its first turn would not fit');
    assert.equal(result.spentUsd, 0.6);
    assert.equal(result.maxUsd, 1);
    assert.ok(result.spentUsd <= result.maxUsd);
    assert.match(result.stoppedBy, /paid cap \$1 reached/);
  } finally { rmSync(out, { recursive: true, force: true }); }
});

test("#6652: the local create stack makes worlds for its one world's creator, and refuses anyone else by name", async () => {
  const made = await localCreate({ directory: 'http://127.0.0.1:9', routesFile: '/nonexistent', slugs: '/nonexistent', template: 'hello-hamlet', maker: 'newcomer' });
  const create = (who) => fetch(`${made.url}/v1/worlds`, { method: 'POST', headers: { authorization: `Bearer test:${who}`, 'content-type': 'application/json' },
    body: JSON.stringify({ key: `k-${who}`, name: `w-${who}`, label: 'W', template: 'hello-hamlet' }) }).then(async (r) => [r.status, (await r.json()).refused]);
  try {
    assert.deepEqual(await create('other'), [403, 'not-the-creator']);
    assert.deepEqual(await create('newcomer'), [503, 'world-starting'], 'the maker is answered as the directory\'s create is');
  } finally { made.close(); }
});

test('#6932: the old page serves its agents the pinned release, so <world>/soul.mjs is the pin\'s client, never a build of the carried tree', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'souls-6932-')), sha = (b) => createHash('sha256').update(b).digest('hex');
  try {
    // a release file as soul's release workflow packs one, and the pin naming it by hash and length
    const set = join(dir, 'set'), version = '9.8.7', client = Buffer.from(`#!/usr/bin/env node\nconst VERSION = "${version}";\n`);
    mkdirSync(set);
    writeFileSync(join(set, 'eden.mjs'), client); writeFileSync(join(set, 'soul.mjs'), client); writeFileSync(join(set, 'creator.md'), '# Start\n');
    const files = ['eden.mjs', 'soul.mjs', 'creator.md'].map((name) => { const b = readFileSync(join(set, name)); return { name, version, bytes: b.length, sha256: sha(b) }; });
    writeFileSync(join(set, 'soul-client.json'), JSON.stringify({ contract: 'souls-v2/1', version, bytes: client.length, sha256: sha(client), minVersion: '0.0.0', files }));
    const tar = join(dir, `soul-client-${version}.tar`);
    assert.equal(spawnSync('tar', ['-cf', tar, '-C', set, '.'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }).status, 0);
    const b = readFileSync(tar), pin = { version, sha256: sha(b), bytes: b.length, kit: { version: '2.1', protocol: 2 }, minVersion: '9.8.0', supported: [] };
    const out = join(dir, 'client');
    await pinnedClient(out, { pin, from: tar, cache: join(dir, 'cache'), protocol: 2 });
    // the served set read as data (K14: nothing outside v2/ imports from it): the files serve.mjs answers with
    assert.equal(sha(readFileSync(join(out, 'soul.mjs'))), sha(client), 'soul.mjs is the pinned release\'s client');
    assert.equal(readFileSync(join(out, 'creator.md'), 'utf8'), '# Start\n');
    assert.equal(JSON.parse(readFileSync(join(out, 'release.json'), 'utf8')).sha256, pin.sha256, 'the served set names the pin');
    assert.equal(JSON.parse(readFileSync(join(out, 'soul-client.json'), 'utf8')).version, version);
    // a file that is not the pin's is refused, and nothing is served from it
    await assert.rejects(pinnedClient(join(dir, 'other'), { pin: { ...pin, sha256: '0'.repeat(64) }, from: tar, cache: join(dir, 'cache-2'), protocol: 2 }), { code: 'pin.hash-mismatch' });
  } finally { rmSync(dir, { recursive: true, force: true }); }
  // both of old-page's paths (the old page's world and --create's) serve that set; neither builds this tree's client
  const src = readFileSync(new URL('./old-page.mjs', import.meta.url), 'utf8');
  assert.equal(src.match(/await pinnedClient\(client\b/g)?.length, 2);
  assert.doesNotMatch(src, /served\/build\.mjs/);
});

test('placeIn: the room lookup asks within the client\'s find limit and finds the building\'s room (#8722)', async () => {
  const { placeIn } = await import('./director.mjs');
  // as the client answers: `--limit` above 50 is refused `find.limit` (soul's findLimit), else the rows
  const client = (rooms) => ({ asked: [], async cli(...w) {
    this.asked.push(w.join(' '));
    if (w[1] === 'room') {
      const i = w.indexOf('--limit'), n = i >= 0 ? Number(w[i + 1]) : 8;
      if (!(Number.isInteger(n) && n >= 1 && n <= 50)) return { ok: false, code: 'find.limit', detail: 'limit is 1 to 50' };
      return { found: rooms.slice(0, n) };
    }
    return { found: [{ id: 'b-1', name: 'Tea House', kind: 'eden:house' }] };
  } });
  const rooms = [{ id: 'r-9', name: 'Hall', kind: 'eden:room', in: 'Town Hall' }, { id: 'r-2', name: 'Parlour', kind: 'eden:room', in: 'Tea House, Garden' }];
  const v2 = client(rooms);
  assert.equal((await placeIn(v2, 'tea house'))?.id, 'r-2', 'a walk to a building goes into its room');
  assert.ok(v2.asked.some((a) => /^find room --limit (\d+)$/.test(a) && Number(/\d+$/.exec(a)[0]) <= 50), v2.asked.join('; '));
  // a lookup the client refuses stops with its reason; it never reads as "no room"
  const refusing = { async cli(...w) { return w[1] === 'room' ? { ok: false, code: 'find.limit', detail: 'limit is 1 to 50' } : { found: [{ id: 'b-1', name: 'Tea House', kind: 'eden:house' }] }; } };
  await assert.rejects(placeIn(refusing, 'tea house'), /find\.limit/);
});
