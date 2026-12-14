#!/usr/bin/env node
// The setup of a live sitting (docs/release.md, "A world for a live sitting"), rehearsed on this machine: the prod-like
// local stack (old-page.mjs --create), the world's owner its test person, fake minds, loopback only. Each command is the
// operator's own and each approval goes through stage-world.mjs as the workflow runs it; only the sign-in differs.
//
//   node tools/release/stage-world.rehearsal.mjs       (needs what tools/playtest/rack-bay/site.mjs local needs)
//
// Prints one JSON line a step, then {"ok": true|false}. Everything it started is ended and its folder removed.
import { execFile } from 'node:child_process';
import { randomBytes, createHash } from 'node:crypto';
import { mkdtempSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { REPO_ROOT } from '../lib/paths.mjs';
import { startOldPage } from '../playtest/arena/new-engine/old-page.mjs';
import { jsonLines, testOwner } from '../playtest/rack-bay/staged.mjs';
import { sharedRun } from '../playtest/lib/served-run.mjs';
import { main } from './stage-world.mjs';

const SOULS = ['Foreman', 'Ada', 'Bo', 'Cy', 'Di'];
const dir = realpathSync(mkdtempSync(join(tmpdir(), 'stage-')));
const t0 = Date.now();
const step = (name, facts = {}) => console.log(JSON.stringify({ step: name, s: Math.round((Date.now() - t0) / 1000), ...facts }));
const must = (ok, what) => { if (!ok) throw new Error(what); };

/** `node <args>` as the operator types it, with the home it names. → its JSON lines, the last one its answer */
const node = (args, home, ms = 120_000) => new Promise((done) => execFile(process.execPath, args, { cwd: dir, timeout: ms, maxBuffer: 1 << 24,
  env: { PATH: process.env.PATH, HOME: dir, SOULS_HOME: home, BRAIN_MODE: 'fake' } }, (_, out, err) => {
  const lines = jsonLines(out);
  done({ lines, answer: lines.at(-1) ?? { ok: false, raw: `${out}${err}`.slice(-300) } });
}));

let stack = null;
async function run() {
  stack = await startOldPage({ template: 'worlds/templates/empty/genesis.json', dir: join(dir, 'stack'), create: true, history: false });
  step('the local site');
  // the owner as the ticket's is, but for the sign-in. This stack's directory stand-in answers the owner's own worlds.
  const signIn = async () => {
    const owner = testOwner(stack.base);
    return { ...owner, post: (path, body) => (path !== '/v1/worlds/mine' ? owner.post(path, body)
      : fetch(`${stack.made.url}${path}`, { method: 'POST', headers: { authorization: 'Bearer test:Ada' } }).then(async (r) => ({ status: r.status, body: await r.json() }))) };
  };
  const said = [];
  // the local template is the same Empty plain, under its file's name
  const stage = async (argv, env = {}) => { const code = await main([...argv, '--site', stack.base], env, { signIn, template: 'genesis', say: (l) => said.push(String(l)) }); return { code, line: said.at(-1) }; };

  await stage(['key', '--dir', join(dir, 'op')]);
  const key = said.pop(), make = ['make', '--world', 'Rack demo', '--key', key, '--out', join(dir, 'keep')];
  const first = await stage(make), stageFile = () => readFileSync(join(dir, 'keep/stage.json'), 'utf8');
  must(first.code === 0 && JSON.parse(stageFile()).made, first.line);
  const open = async () => { await stage(['open', '--dir', join(dir, 'op'), '--file', join(dir, 'keep/stage.json')]); const [url, address, grant] = said.pop().split(' '); return { url, world: address, grant }; };
  const { grant, ...world } = await open(), files = [stageFile()];
  must(grant, 'the operator could not open what was sealed');
  const list = (await (await fetch(`${stack.base}/__sim/worlds.json`)).json()).worlds.map((w) => w.slug);
  must(!list.includes(world.world), 'the world is on the public list');
  const again = await stage(make);
  must(again.code === 0 && JSON.parse(stageFile()).made === false && stack.made.rows.size === 1, 'the same name made a second world');
  files.push(stageFile());
  must((await open()).url === world.url, 'the second run sealed another world');
  step('the world', { made: 1, askedAgain: 'kept', onPublicList: false });

  // one installation of the client the world serves; the operator's home holds the creator and the Foreman, and each
  // builder has a home of its own, holding only its Soul (#6392)
  const client = join(dir, 'soul.mjs'), god = join(dir, 'operator/.souls'), homeOf = (name) => (name === 'Foreman' ? god : join(dir, name, '.souls'));
  for (const name of SOULS) mkdirSync(homeOf(name), { recursive: true });
  sharedRun().home(god, () => Promise.all([node([client, 'god', 'quit'], god, 10_000), node([client, 'quit', '--soul', 'Foreman'], god, 10_000)]));
  for (const name of SOULS.slice(1)) sharedRun().home(homeOf(name), () => node([client, 'quit', '--soul', name], homeOf(name), 10_000));
  writeFileSync(client, Buffer.from(await (await fetch(new URL('soul.mjs', world.url))).arrayBuffer()));
  const asked = [];
  const ask = async (words, home) => { const { lines, answer } = await node([client, ...words], home); const a = lines.find((l) => l.code && l.step === 'approve'); must(a, `${words.slice(0, 2).join(' ')}: ${answer.code ?? answer.raw}`); asked.push(a.code); return a.code; };
  const approve = async (pairs) => stage(['approve', '--world', world.world], { PAIRS: Object.entries(pairs).map(([n, c]) => `${n}=${c}`).join(',') });

  // every request at once, each from its own home: one approval run answers all six
  const codes = { creator: await ask(['god', 'pair', world.url, '--creator', grant], god) };
  for (const name of SOULS) codes[name] = await ask(['pair', world.url, '--name', name], homeOf(name));
  // a stranger who somehow has the grant asks in the same minutes, for this world and for another
  const stranger = async (over) => (await (await fetch(`${stack.base}/v1/pair/request`, { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ secret_hash: createHash('sha256').update(randomBytes(32)).digest('hex'), device: 'elsewhere', label: 'souls-god.mjs', creator: grant, scope: 'creator', ...over }) })).json()).code;
  const same = await stranger({ world: world.world }), other = await stranger({ world: 'dev' }), none = await stranger({});
  for (const [name, code] of [['another world', other], ['no world', none]]) {
    const r = await approve({ ...codes, creator: code });
    must(r.code === 1 && /nothing was approved/.test(r.line), `a creator request for ${name} was approved`);
  }
  must((await approve({ creator: codes.Foreman })).code === 1, 'a Soul\'s code was approved as the creator');
  must((await approve({ Ada: codes.Bo })).code === 1, 'Bo\'s request was approved as Ada');
  const all = await approve(codes);
  must(all.code === 0, all.line);
  const waits = await testOwner(stack.base).post('/v1/pair/show', { code: same });
  must(waits.status === 200 && waits.body.code === same, 'the stranger\'s request did not stay unanswered');
  step('the creator and five Souls approved in one run; four wrong requests refused, one of a stranger left unanswered');

  const seats = {};
  const creator = async (...words) => (await node([client, 'god', ...words], god)).answer;
  const started = await creator('start');
  must(started.ok !== false, `god start: ${started.code ?? started.raw}`);
  for (const name of SOULS) { const { answer } = await node([client, 'start', '--soul', name], homeOf(name)); must(answer.ok !== false, `start ${name}: ${answer.code ?? answer.raw}`); }
  // always by name (#8283)
  for (const name of SOULS) {
    let s = null;
    for (let i = 0; i < 60 && !s?.body; i++) { if (i) await new Promise((r) => setTimeout(r, 1000)); s = (await node([client, 'status', '--soul', name], homeOf(name))).answer; }
    must(s?.body, `${name} has no body: ${s?.code ?? s?.raw ?? 'none'}`);
    seats[name] = { soul: s.soul, body: s.body };
  }
  for (const k of ['soul', 'body']) must(new Set(SOULS.map((n) => seats[n][k])).size === SOULS.length, `two Souls share a ${k}`);
  step('five Souls, each builder in a home of its own', { homes: 5, distinctSouls: 5, distinctBodies: 5 });
  const twice = await approve({ Ada: same });
  must(twice.code === 1, 'a second Ada was approved');

  // the creator's client is ready once its copy of the world holds the ground
  let ground = false, state = null;
  for (let i = 0; i < 60 && !ground; i++) { if (i) await new Promise((r) => setTimeout(r, 1000)); state = await creator('describe'); ground = (state.nodes ?? []).some((n) => /:ground(@|$)/.test(n.kind)); }
  must(ground, `the creator sees no ground: ${JSON.stringify({ status: await creator('status'), describe: state }).slice(0, 600)}`);
  const placed = await node([join(REPO_ROOT, 'tools/playtest/rack-bay/site.mjs'), 'place', '--god', JSON.stringify([process.execPath, client, 'god']),
    '--list', join(REPO_ROOT, 'tools/playtest/rack-bay/fixtures/single-bay-east-final-sheet.json'), '--plan', 'mars:deck_single', '--at', '4,8.5'], god);
  must(placed.answer.ok === true, `site.mjs place: ${JSON.stringify(placed.answer).slice(0, 300)}`);
  step('the site placed by the creator', { plan: 'mars:deck_single', parts: Object.keys(placed.answer.stock).length });

  const out = [...said, ...files].join('\n').toLowerCase();
  for (const secret of ['Rack demo', world.world, world.url, grant, ...asked, same, other, none]) must(!out.includes(secret.toLowerCase()), 'a public line or file held the world\'s name or address, a code or the grant');
  step('no name, address, code or grant in any public line or file', { lines: said.length, files: files.length, codes: asked.length + 3 });
}

let failed = null;
try { await run(); } catch (e) { failed = String(e?.message ?? e).split('\n')[0]; }
await sharedRun().stop?.().catch(() => {});
await stack?.stop().catch(() => {});
rmSync(dir, { recursive: true, force: true });
console.log(JSON.stringify({ ok: !failed, ...(failed ? { failed } : {}), s: Math.round((Date.now() - t0) / 1000) }));
process.exit(failed ? 1 : 0);
