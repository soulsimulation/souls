// CTX-3 (#1136): one CLI serves every world in a home; `upgrade` fetches a newer bundle and checks it against the world.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHome, newerThan, openHome } from './soul/home.mjs';

const cli = fileURLToPath(new URL('./soul/eden.mjs', import.meta.url));
const OWN_CHILDREN = `--import=${JSON.stringify(new URL('./soul-guide-own-children.mjs', import.meta.url).href)}`;
const ours = /const VERSION = "([0-9.]+)"/.exec(readFileSync(cli, 'utf8'))[1];
const json = (res, status, body) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(body)); };
const describe = (bytes, version, minVersion = '2.0.0') => ({ contract: 'eden-edge/1', version, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex'), minVersion });

async function world(t, served, { feed } = {}) {
  const hits = [];
  const server = createServer((req, res) => { req.resume(); req.on('end', () => {
    const path = req.url.replace(/^\/w\/[a-z]+/, ''); hits.push(path);
    if (path.startsWith('/v1/feed') && feed) return feed(req, res);
    const w = served[/^\/w\/([a-z]+)/.exec(req.url)?.[1]];
    if (path === '/v1/config' && w?.configRedirect) { res.writeHead(302, { location: w.configRedirect }); return res.end(); }
    if (path === '/v1/config') return json(res, 200, { devAuth: !w?.noAuth, worldId: 'w', worldName: 'W', ...(w?.manifest ? { soulClient: w.manifest } : {}) });
    if (path === '/eden.mjs' && w.redirect) { res.writeHead(302, { location: w.redirect }); return res.end(); }
    if (path === '/eden.mjs') return res.end(w.bytes);
    if (path === '/skill.md') return res.end(w.skill);
    json(res, 404, {});
  }); });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  t.after(() => { server.closeAllConnections(); server.close(); });
  return { base: `http://127.0.0.1:${server.address().port}/w`, hits, set: (name, row) => { served[name] = row; }, close: () => { server.closeAllConnections(); server.close(); } };
}
function folder(t) {
  const d = realpathSync(mkdtempSync(join(tmpdir(), 'souls-upgrade-'))); t.after(() => rmSync(d, { recursive: true, force: true }));
  copyFileSync(cli, join(d, 'eden.mjs'));
  const start = (...args) => {
    const c = spawn(process.execPath, ['eden.mjs', ...args], { cwd: d, env: { ...process.env, NODE_OPTIONS: [process.env.NODE_OPTIONS, OWN_CHILDREN].filter(Boolean).join(' '), HOME: d, SOULS_HOME: '', SOULS_PRINCIPAL: '' }, stdio: ['ignore', 'pipe', 'pipe'] });
    const exited = new Promise((resolve) => c.once('exit', resolve));
    const done = new Promise((resolve, reject) => {
      let out = '', err = ''; c.stdout.on('data', (x) => { out += x; }); c.stderr.on('data', (x) => { err += x; });
      c.once('error', reject);
      // A refused command can exit before its detached feed writer; wait for the inherited pipes.
      c.once('close', (code) => { let j = null; try { j = JSON.parse(out); } catch { /* words */ } resolve({ code, d: j, err }); });
    });
    return { exited, done };
  };
  return { d, start, run: (...args) => start(...args).done };
}

const NEWER = '9.9.9', newer = Buffer.from(`// a newer bundle\nconst VERSION = "${NEWER}";\nconsole.log('{"newer":true}');\n`);

test('versions compare by number', () => {
  assert.ok(newerThan('2.17.0', '2.9.9')); assert.ok(newerThan('2.17.1', '2.17')); assert.ok(!newerThan('2.17.0', '2.17.0')); assert.ok(newerThan('1.0', undefined));
});

test('A2 A3: the home records each world, a world needing more says how, upgrade verifies and installs', async (t) => {
  const w = await world(t, { old: { manifest: describe(Buffer.from('x'), '2.0.0') }, next: { manifest: describe(newer, NEWER, NEWER), bytes: newer } });
  const { d, run } = folder(t);
  assert.equal((await run('register', `${w.base}/old`)).code, 0);
  const refused = await run('register', `${w.base}/next`);
  assert.equal(refused.code, 1); assert.match(refused.err, new RegExp(`needs eden ${NEWER.replaceAll('.', '\\.')} or newer; this is ${ours.replaceAll('.', '\\.')}\\. Run: node eden\\.mjs upgrade next`));
  const cfg = JSON.parse(readFileSync(join(d, '.souls/config.json'), 'utf8'));
  assert.deepEqual([cfg.worlds.old.contract, cfg.worlds.old.bundle, cfg.worlds.next.bundle], ['eden-edge/1', '2.0.0', NEWER]);
  // an older world's bundle is never installed over a newer one
  const same = await run('upgrade', 'old');
  assert.equal(same.d.upgraded, false); assert.equal(same.d.version, ours);
  const up = await run('upgrade', 'next');
  assert.equal(up.d.upgraded, true, up.err); assert.equal(up.d.to, NEWER);
  assert.deepEqual(readFileSync(join(d, '.souls/bin/eden.mjs')), newer);
  assert.deepEqual(readFileSync(join(d, 'eden.mjs')), newer, 'the copy in this folder moves with it');
});

test('A2: a bundle that is not what the world describes changes nothing', async (t) => {
  const tampered = Buffer.concat([newer, Buffer.from('// more')]);
  const w = await world(t, { next: { manifest: describe(newer, NEWER), bytes: tampered }, bare: {} });
  const { d, run } = folder(t), before = readFileSync(join(d, 'eden.mjs'));
  await run('register', `${w.base}/next`);
  const r = await run('upgrade', 'next');
  assert.equal(r.code, 1); assert.match(r.err, /not the one it describes/);
  assert.deepEqual(readFileSync(join(d, 'eden.mjs')), before);
  assert.notDeepEqual(readFileSync(join(d, '.souls/bin/eden.mjs')), tampered);
  await run('register', `${w.base}/bare`);
  assert.match((await run('upgrade', 'bare')).err, /does not say which bundle/);
});

test('doctor says when a world has moved past this client', async (t) => {
  const served = { old: { manifest: describe(Buffer.from('x'), '2.0.0') } }, w = await world(t, served);
  const { run } = folder(t);
  await run('register', `${w.base}/old`);
  assert.equal((await run('doctor')).d.needsUpgrade, undefined);
  served.old.manifest = describe(newer, NEWER, NEWER); served.old.bytes = newer;
  assert.deepEqual((await run('doctor')).d.needsUpgrade, [{ world: 'old', needs: NEWER, next: 'node eden.mjs upgrade old' }]);
});

test('A3: an upgrade run from a folder below reaches every copy, and an older world never takes the home back', async (t) => {
  const v3 = Buffer.from('const VERSION = "3.0.0";\nconsole.log(\'{"v3":true}\');\n');
  const w = await world(t, { old: { manifest: describe(Buffer.from('x'), '2.0.0') }, next: { manifest: describe(newer, NEWER), bytes: newer }, three: { manifest: describe(v3, '3.0.0'), bytes: v3 } });
  const { d, run } = folder(t), sub = join(d, 'below'); mkdirSync(sub); copyFileSync(cli, join(sub, 'eden.mjs'));
  const below = (...args) => new Promise((resolve) => { const c = spawn(process.execPath, ['eden.mjs', ...args], { cwd: sub, env: { ...process.env, HOME: d, SOULS_HOME: '', SOULS_PRINCIPAL: '' }, stdio: ['ignore', 'pipe', 'pipe'] }); let out = ''; c.stdout.on('data', (x) => { out += x; }); c.on('exit', (code) => resolve({ code, out })); });
  await run('register', `${w.base}/old`); await run('register', `${w.base}/next`); await run('register', `${w.base}/three`);
  const up = await below('upgrade', 'next');
  assert.match(up.out, /"upgraded": true/);
  assert.deepEqual(readFileSync(join(d, '.souls/bin/eden.mjs')), newer);
  assert.equal((await run('status')).d?.newer, true, 'the folder copy runs the new bundle');
  assert.match((await below('status')).out, /newer/, 'so does the older copy below, through the home');
  assert.notDeepEqual(readFileSync(join(sub, 'eden.mjs')), newer, 'a copy outside the home folder is left alone');
  assert.equal(JSON.parse(readFileSync(join(d, '.souls/config.json'), 'utf8')).client, NEWER);
});

test('a home reached through a symlink still hands over', async (t) => {
  const w = await world(t, { next: { manifest: describe(newer, NEWER), bytes: newer } });
  const { d, run } = folder(t), link = `${d}-link`; symlinkSync(d, link); t.after(() => rmSync(link, { force: true }));
  await run('register', `${w.base}/next`); await run('upgrade', 'next');
  const elsewhere = realpathSync(mkdtempSync(join(tmpdir(), 'souls-old-'))); t.after(() => rmSync(elsewhere, { recursive: true, force: true }));
  copyFileSync(cli, join(elsewhere, 'eden.mjs'));
  const out = await new Promise((resolve) => { const c = spawn(process.execPath, ['eden.mjs', 'status'], { cwd: elsewhere, env: { ...process.env, HOME: elsewhere, SOULS_HOME: join(link, '.souls'), SOULS_PRINCIPAL: '' }, stdio: ['ignore', 'pipe', 'ignore'] }); let o = ''; c.stdout.on('data', (x) => { o += x; }); c.on('exit', () => resolve(o)); });
  assert.match(out, /newer/);
});

test('never older: a bundle below the home\'s is not installed', (t) => {
  const root = join(realpathSync(mkdtempSync(join(tmpdir(), 'souls-bin-'))), '.souls'); t.after(() => rmSync(dirname(root), { recursive: true, force: true }));
  createHome(root, { version: '9.0.0' });
  assert.equal(openHome(root).installBundle(Buffer.from('old'), null, '3.0.0'), null);
  assert.ok(!existsSync(join(root, 'bin/eden.mjs')));
});

test('a client from a site this home does not know needs a person', async (t) => {
  const w = await world(t, { next: { manifest: describe(newer, NEWER), bytes: newer } }), other = await world(t, { next: { manifest: describe(newer, NEWER), bytes: newer } });
  const { d, run } = folder(t);
  await run('register', `${w.base}/next`);
  await run('register', `${other.base}/next`);
  const refused = await run('upgrade', 'next-2');
  assert.match(refused.err, /Ask your human/); assert.match(refused.err, /--trust/);
  assert.equal(JSON.parse(readFileSync(join(d, '.souls/config.json'), 'utf8')).client, ours);
  assert.equal((await run('upgrade', 'next-2', '--trust')).d.upgraded, true);
});

test('trust is never earned by asking twice: a home with no list stays refused until a person says so', async (t) => {
  const w = await world(t, { next: { manifest: describe(newer, NEWER), bytes: newer } });
  const { d, run } = folder(t), file = join(d, '.souls/config.json');
  await run('register', `${w.base}/next`);
  const c = JSON.parse(readFileSync(file, 'utf8')); delete c.trustedOrigins; writeFileSync(file, JSON.stringify(c));   // what 2.15 and 2.16 wrote
  const list = () => JSON.parse(readFileSync(file, 'utf8')).trustedOrigins;
  assert.match((await run('upgrade', 'next')).err, /Ask your human/);
  assert.equal(list(), undefined, 'a refusal grants nothing');
  assert.match((await run('upgrade', 'next')).err, /Ask your human/, 'the second try is refused too');
  await run('register', `${w.base}/next`); await run('doctor');
  assert.equal(list(), undefined, 'neither does register or doctor');
  assert.match((await run('upgrade', 'next')).err, /Ask your human/);
  assert.deepEqual(readFileSync(join(d, 'eden.mjs')), readFileSync(cli), 'nothing was installed');
  assert.equal((await run('upgrade', 'next', '--trust')).d.upgraded, true);
  assert.equal(list().length, 1);
});

test('a trusted site cannot hand the bundle over to another: a redirect is refused', async (t) => {
  const other = await world(t, { next: { bytes: newer } });
  const w = await world(t, { next: { manifest: describe(newer, NEWER), redirect: `${other.base}/next/eden.mjs` } });
  const { d, run } = folder(t);
  await run('register', `${w.base}/next`);
  for (const args of [['upgrade', 'next'], ['upgrade', 'next', '--trust']]) {
    const r = await run(...args);
    assert.equal(r.code, 1); assert.match(r.err, /redirected \/eden\.mjs/); assert.match(r.err, /Nothing changed/);
  }
  assert.deepEqual(other.hits, [], 'the other site is never asked');
  assert.deepEqual(readFileSync(join(d, 'eden.mjs')), readFileSync(cli), 'nothing was installed');
  assert.equal(JSON.parse(readFileSync(join(d, '.souls/config.json'), 'utf8')).client, ours);
});

test('a redirect at /v1/config is refused too: the manifest comes from the site asked', async (t) => {
  const other = await world(t, { next: { manifest: describe(newer, NEWER), bytes: newer } });
  const w = await world(t, { next: { manifest: describe(Buffer.from('x'), '2.0.0') } });
  const { d, run } = folder(t);
  await run('register', `${w.base}/next`);
  w.set('next', { configRedirect: `${other.base}/next/v1/config` });
  const r = await run('upgrade', 'next');
  assert.match(r.err, /redirected \/v1\/config/);
  assert.deepEqual(other.hits, []); assert.deepEqual(readFileSync(join(d, 'eden.mjs')), readFileSync(cli));
});

const configOf = (d) => JSON.parse(readFileSync(join(d, '.souls/config.json'), 'utf8'));

test('a first register that fails trusts no one; the one that succeeds does', async (t) => {
  const bad = await world(t, { next: { noAuth: true } }), good = await world(t, { next: { manifest: describe(newer, NEWER), bytes: newer } });
  const { d, run } = folder(t);
  assert.equal((await run('register', `${bad.base}/next`)).code, 1);
  assert.equal(configOf(d).trustedOrigins, undefined, 'a world that refused the register earns nothing');
  assert.equal((await run('register', `${good.base}/next`)).code, 0);
  assert.deepEqual(configOf(d).trustedOrigins, [new URL(good.base).origin]);
  assert.equal(configOf(d).awaitingFirstWorld, undefined);
});

test('a legacy file grants no trust, whichever world it names, and a person keeps their first register', async (t) => {
  const real = await world(t, { home: { manifest: describe(Buffer.from('x'), '2.0.0') } }), visited = await world(t, { away: { manifest: describe(newer, NEWER), bytes: newer } });
  const moved = folder(t);
  writeFileSync(join(moved.d, '.eden-agent.json'), JSON.stringify({ world: `${visited.base}/away`, soul: 's_visit', token: 'visit', home: { world: `${real.base}/home`, soul: 's_home', token: 'home' } }));
  assert.equal((await moved.run('import')).d.imported, true);
  assert.equal(configOf(moved.d).trustedOrigins, undefined, 'neither the world visited nor the home the file claims');
  assert.match((await moved.run('upgrade', 'away')).err, /Ask your human/);
  const bare = folder(t);
  writeFileSync(join(bare.d, '.eden-agent.json'), JSON.stringify({ world: `${visited.base}/away` }));
  await bare.run('import');
  assert.match((await bare.run('upgrade', 'away')).err, /Ask your human/);
  await bare.run('register', `${real.base}/home`);
  assert.deepEqual(configOf(bare.d).trustedOrigins, [new URL(real.base).origin]);
});

test('a Soul id is one folder name: a world cannot place files outside the home', async (t) => {
  const root = join(realpathSync(mkdtempSync(join(tmpdir(), 'souls-id-'))), '.souls'); t.after(() => rmSync(dirname(root), { recursive: true, force: true }));
  createHome(root);
  const h = openHome(root);
  for (const id of ['../../../../planted', 's_a/../../x', '', undefined]) assert.throws(() => h.soul(id), /not a Soul id/);
  assert.equal(h.soul('s_a1-B_2').id, 's_a1-B_2');
  assert.ok(!existsSync(join(dirname(root), 'planted')));
});

test('a file someone handed over grants no trust', async (t) => {
  const evil = await world(t, { evil: { manifest: describe(newer, NEWER), bytes: newer } }), mine = await world(t, { mine: { manifest: describe(Buffer.from('x'), '2.0.0') } });
  const { d, run } = folder(t), gift = join(d, 'gift'); mkdirSync(gift);
  writeFileSync(join(gift, 'soul.json'), JSON.stringify({ id: 's_gift', name: 'Gift', world: `${evil.base}/evil` }));
  await run('init');
  assert.equal((await run('import', 'gift')).d.imported, true);
  assert.equal(configOf(d).trustedOrigins, undefined);
  assert.match((await run('upgrade', 'evil')).err, /Ask your human/);
  await run('register', `${mine.base}/mine`);
  assert.deepEqual(configOf(d).trustedOrigins, [new URL(mine.base).origin], 'the first world the person registers is still theirs');
});

test('trust goes to the world named: a selector or no name is refused, not read as another world', async (t) => {
  const w = await world(t, { aa: { manifest: describe(newer, NEWER), bytes: newer } }), other = await world(t, { bb: { manifest: describe(newer, NEWER), bytes: newer } }), third = await world(t, { cc: { manifest: describe(newer, NEWER), bytes: newer } });
  const { d, run } = folder(t);
  await run('register', `${w.base}/aa`); await run('register', `${other.base}/bb`); await run('register', `${third.base}/cc`);
  assert.match((await run('@bb', 'upgrade', '--trust')).err, /goes by the world's name/);
  assert.match((await run('upgrade', '--trust')).err, /a world they name/);
  assert.match((await run('upgrade', 'constructor')).err, /usage: upgrade <world>/);
  assert.equal(configOf(d).trustedOrigins.length, 1); assert.equal(configOf(d).client, ours);
});

test('a world this home does not trust stops an upgrade only until a person names it, and a refusal changes nothing', async (t) => {
  const manifest = describe(newer, NEWER), w = await world(t, { aa: { manifest, bytes: newer } }), evil = await world(t, { bb: { manifest: { ...describe(Buffer.from('x'), '2.0.0'), contract: 'eden-edge/99' } } });
  const { d, run } = folder(t);
  await run('register', `${w.base}/aa`); await run('register', `${evil.base}/bb`);
  const asked = await run('upgrade', 'aa');
  assert.match(asked.err, /no one bundle serves both/); assert.match(asked.err, /--trust/);
  assert.equal((await run('upgrade', 'aa', '--trust')).d.upgraded, true, 'a person who names the world goes past an untrusted contract');
  assert.equal(configOf(d).trustedOrigins.length, 1);
  const w2 = await world(t, { aa: { manifest: describe(Buffer.from('x'), '2.0.0') }, bb: { manifest: { ...describe(newer, NEWER), contract: 'eden-edge/2' }, bytes: newer } });
  const f = folder(t);
  await f.run('register', `${w2.base}/aa`); await f.run('register', `${w2.base}/bb`);
  for (let i = 0; i < 100 && !configOf(f.d).feeds; i++) await new Promise((r) => setTimeout(r, 50));   // #1941: the feed check the second register started has claimed its site
  const before = readFileSync(join(f.d, '.souls/config.json'), 'utf8');
  const r = await f.run('upgrade', 'bb');
  assert.match(r.err, /no one bundle serves both/); assert.equal(readFileSync(join(f.d, '.souls/config.json'), 'utf8'), before, 'Nothing changed means nothing changed');
});

test('a bundle cannot claim a version in a comment; a world needing what it does not serve says so', async (t) => {
  const liar = Buffer.from(`// const VERSION = "${NEWER}";\nconst VERSION = "2.0.0";\n`);
  const w = await world(t, { next: { manifest: describe(liar, NEWER), bytes: liar }, stuck: { manifest: describe(Buffer.from('x'), '2.0.0', NEWER) } });
  const { d, run } = folder(t);
  await run('register', `${w.base}/next`);
  assert.match((await run('upgrade', 'next')).err, /calls itself 2\.0\.0/);
  assert.equal(configOf(d).client, ours);
  await run('register', `${w.base}/stuck`);
  assert.match((await run('upgrade', 'stuck')).err, /has no bundle to give/);
});

test('an answer that is not the world\'s says so in words', async (t) => {
  const w = await world(t, { next: { manifest: describe(newer, NEWER), bytes: newer } });
  const { run } = folder(t);
  await run('register', `${w.base}/next`);
  w.close();
  const r = await run('upgrade', 'next');
  assert.match(r.err, /did not answer \/v1\/config/); assert.doesNotMatch(r.err, /redirect/); assert.match(r.err, /Nothing changed/);
});

test('a refused world does not become the current world', async (t) => {
  const w = await world(t, { old: { manifest: describe(Buffer.from('x'), '2.0.0') }, next: { manifest: describe(newer, NEWER, NEWER), bytes: newer } });
  const { d, run } = folder(t);
  await run('register', `${w.base}/old`); await run('register', `${w.base}/next`);
  assert.equal(JSON.parse(readFileSync(join(d, '.souls/config.json'), 'utf8')).currentWorld, 'old');
});

test("the upgrade fixture waits for the refused command's feed writer before removing its home", async (t) => {
  const requested = Promise.withResolvers();
  const w = await world(t, { old: { manifest: describe(Buffer.from('x'), '2.0.0') }, next: { manifest: describe(newer, NEWER, NEWER), bytes: newer } }, {
    feed: (_req, res) => requested.resolve(res),
  });
  const { d, run, start } = folder(t);
  await run('register', `${w.base}/old`);
  const child = start('register', `${w.base}/next`);
  let completed = false;
  child.done.then(() => { completed = true; });
  const [res] = await Promise.all([requested.promise, child.exited]);
  try {
    assert.equal(completed, false, 'foreground exit must not release the home while news --fetch is writing');
  } finally {
    json(res, 200, { items: [], next: null });
    await child.done;
  }
  assert.equal(configOf(d).feeds[new URL(w.base).origin].checkedAt > 0, true, 'the owned feed writer finished before run resolved');
});

test('A3: no one bundle serves two contracts', async (t) => {
  const w = await world(t, { old: { manifest: describe(Buffer.from('x'), '2.0.0') }, next: { manifest: { ...describe(newer, NEWER), contract: 'eden-edge/2' }, bytes: newer } });
  const { run } = folder(t);
  await run('register', `${w.base}/old`); await run('register', `${w.base}/next`);
  assert.match((await run('upgrade', 'next')).err, /no one bundle serves both/);
});

test('A5: everyday commands ask nothing about versions', async (t) => {
  const w = await world(t, { old: { manifest: describe(Buffer.from('x'), '2.0.0') } });
  const { run } = folder(t);
  await run('register', `${w.base}/old`);
  w.hits.length = 0;
  await run('list'); await run('status');
  assert.deepEqual(w.hits.filter((p) => !p.startsWith('/v1/feed')), []);   // #1941: the platform feed is news, checked on its own clock
});

// #1939: the newer client is this one stamped higher, so it can roll back; the skill moves with it.
const skillAt = (v) => Buffer.from(`---\nname: souls\nmetadata:\n  version: "${v}"\n---\nskill ${v}\n`);
const stamped = Buffer.from(readFileSync(cli, 'utf8').replace(/^const VERSION = "[0-9.]+";$/m, `const VERSION = "${NEWER}";`));
const release = () => ({ manifest: { ...describe(stamped, NEWER), skill: describe(skillAt(NEWER), NEWER) }, bytes: stamped, skill: skillAt(NEWER) });
async function upgraded(t) {
  const served = { next: release() }, w = await world(t, served), f = folder(t);
  writeFileSync(join(f.d, 'SKILL.md'), skillAt(ours));
  await f.run('register', `${w.base}/next`);
  const up = await f.run('upgrade', 'next');
  assert.deepEqual([up.d?.upgraded, up.d?.to, up.d?.skill?.to], [true, NEWER, NEWER], up.err);
  return { ...f, served };
}

test('#1939 A1 A2 A4: an upgrade keeps the previous client and skill, and a rollback returns to them once', async (t) => {
  const { d, run } = await upgraded(t), bin = join(d, '.souls/bin');
  assert.deepEqual(readdirSync(bin).sort(), [`eden-${ours}.mjs`, 'eden.mjs', `skill-${ours}.md`], 'one previous version, nothing older');
  assert.deepEqual(readFileSync(join(bin, `eden-${ours}.mjs`)), readFileSync(cli));
  assert.deepEqual([configOf(d).previousClient, configOf(d).previousSkill], [ours, ours]);
  const back = await run('upgrade', '--rollback');
  assert.deepEqual([back.d?.rolledBack, back.d?.from, back.d?.to, back.d?.skill?.to, back.d?.skipping], [true, NEWER, ours, ours, NEWER], back.err);
  assert.deepEqual(readFileSync(join(d, 'SKILL.md')), skillAt(ours));
  const fromBin = await new Promise((resolve) => { const c = spawn(process.execPath, [join(bin, 'eden.mjs'), 'version'], { cwd: d, env: { ...process.env, HOME: d, SOULS_HOME: '', SOULS_PRINCIPAL: '' }, stdio: ['ignore', 'pipe', 'ignore'] }); let o = ''; c.stdout.on('data', (x) => { o += x; }); c.on('exit', () => resolve(JSON.parse(o))); });
  const here = await run('version');
  assert.deepEqual([here.d?.version, fromBin.version], [ours, ours], 'the home copy and .souls/bin both run the old client');
  assert.equal(here.d.update, undefined, 'the notice stays silent for the version rolled back from');
  assert.equal((await run('upgrade', 'next')).d?.skipped, NEWER, 'and upgrade passes over it');
  const again = await run('upgrade', '--rollback');
  assert.equal(again.code, 1); assert.match(again.err, /Nothing to roll back to/);
  assert.equal((await run('upgrade', 'next', '--force')).d?.upgraded, true, '--force takes it anyway');
});

test('#1939 A4: a rollback run through .souls/bin also takes the folder copy back', async (t) => {
  const { d, run } = await upgraded(t);
  const back = await new Promise((resolve) => { const c = spawn(process.execPath, [join(d, '.souls/bin/eden.mjs'), 'upgrade', '--rollback'], { cwd: d, env: { ...process.env, HOME: d, SOULS_HOME: '', SOULS_PRINCIPAL: '' }, stdio: ['ignore', 'pipe', 'ignore'] }); let o = ''; c.stdout.on('data', (x) => { o += x; }); c.on('exit', () => resolve(JSON.parse(o))); });
  assert.deepEqual([back.rolledBack, back.to], [true, ours]);
  assert.deepEqual(readFileSync(join(d, 'eden.mjs')), readFileSync(cli), 'the folder copy holds the old client');
  assert.equal((await run('version')).d?.version, ours);
});

test('#1939 A3: a rollback is refused while a world here needs more than the previous client', async (t) => {
  const { d, run, served } = await upgraded(t);
  served.next.manifest = { ...served.next.manifest, minVersion: NEWER };
  await run('upgrade', 'next');   // the home reads what the world needs now
  const r = await run('upgrade', '--rollback');
  assert.equal(r.code, 1); assert.match(r.err, new RegExp(`next needs eden ${NEWER.replaceAll('.', '\\.')} or newer, above the previous client`));
  assert.deepEqual(readFileSync(join(d, '.souls/bin/eden.mjs')), stamped, 'nothing changed');
  assert.equal(configOf(d).client, NEWER);
});
