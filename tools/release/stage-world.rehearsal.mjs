#!/usr/bin/env node
// The setup of a live sitting (docs/release.md, "A world for a live sitting"), rehearsed on this machine: the prod-like
// local stack (old-page.mjs --create), the world's owner its test person, fake minds, loopback only. Each command is the
// operator's own and each approval goes through stage-world.mjs as the workflow runs it; only the sign-in differs.
// The setup approved on #6392 (#8291): one client; the creator in a home of its own; the Foreman, Ada, Bo, Cy and Di in
// one shared home; five approval runs, the creator with the Foreman, then each builder alone, each asked only once the
// one before is approved and started; the three sites of #6499 placed; the clients quit and the Souls retired. Not
// here: the real sign-in, the real directory's list and archive, and the agents.
//
//   node tools/release/stage-world.rehearsal.mjs       (needs what tools/playtest/rack-bay/site.mjs local needs)
//
// Prints one JSON line a step, then {"ok": true|false}. Everything it started is ended and its folder removed.
import { execFile, execFileSync } from 'node:child_process';
import { randomBytes, createHash } from 'node:crypto';
import { mkdtempSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { REPO_ROOT } from '../lib/paths.mjs';
import { startOldPage } from '../playtest/arena/new-engine/old-page.mjs';
import { jsonLines, testOwner } from '../playtest/rack-bay/staged.mjs';
import { sharedRun } from '../playtest/lib/served-run.mjs';
import { endWorld, main } from './stage-world.mjs';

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
  const said = [], signedIn = await signIn();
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

  // one installation of the client the world serves; the creator in a home of its own, and one ordinary Soul home for
  // all five Souls beside it, the Foreman and the four builders (#6392's approved setup, #6499's one-home rule)
  const client = join(dir, 'soul.mjs'), god = join(dir, 'creator/.souls'), home = join(dir, 'souls/.souls');
  for (const h of [god, home]) mkdirSync(h, { recursive: true });
  const quitAll = async () => { for (const name of SOULS) await node([client, 'quit', '--soul', name], home, 10_000); };
  sharedRun().home(god, () => node([client, 'god', 'quit'], god, 10_000));
  sharedRun().home(home, quitAll);
  writeFileSync(client, Buffer.from(await (await fetch(new URL('soul.mjs', world.url))).arrayBuffer()));
  const asked = [];
  const ask = async (words, at) => { const { lines, answer } = await node([client, ...words], at); const a = lines.find((l) => l.code && l.step === 'approve'); must(a, `${words.slice(0, 2).join(' ')}: ${answer.code ?? answer.raw}`); asked.push(a.code); return a.code; };
  const approve = async (pairs) => stage(['approve', '--world', world.world], { PAIRS: Object.entries(pairs).map(([n, c]) => `${n}=${c}`).join(',') });
  const creator = async (...words) => (await node([client, 'god', ...words], god)).answer;
  // always by name (#8283): every command in the shared home names its Soul
  const seats = {};
  const born = async (name) => {
    const { answer } = await node([client, 'start', '--soul', name], home);
    must(answer.ok !== false, `start ${name}: ${answer.code ?? answer.raw}`);
    let s = null;
    for (let i = 0; i < 60 && !s?.body; i++) { if (i) await new Promise((r) => setTimeout(r, 1000)); s = (await node([client, 'status', '--soul', name], home)).answer; }
    must(s?.body, `${name} has no body: ${s?.code ?? s?.raw ?? 'none'}`);
    seats[name] = { soul: s.soul, body: s.body };
  };

  // approval 1 of 5: the creator (its own home) and the Foreman (the shared home's first Soul), in one run
  const pair1 = { creator: await ask(['god', 'pair', world.url, '--creator', grant], god), Foreman: await ask(['pair', world.url, '--name', 'Foreman'], home) };
  // a stranger who somehow has the grant asks in the same minutes, for this world and for another
  const stranger = async (over) => (await (await fetch(`${stack.base}/v1/pair/request`, { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ secret_hash: createHash('sha256').update(randomBytes(32)).digest('hex'), device: 'elsewhere', label: 'souls-god.mjs', creator: grant, scope: 'creator', ...over }) })).json()).code;
  const same = await stranger({ world: world.world }), other = await stranger({ world: 'dev' }), none = await stranger({});
  for (const [name, code] of [['another world', other], ['no world', none]]) {
    const r = await approve({ ...pair1, creator: code });
    must(r.code === 1 && /nothing was approved/.test(r.line), `a creator request for ${name} was approved`);
  }
  must((await approve({ creator: pair1.Foreman })).code === 1, 'a Soul\'s code was approved as the creator');
  const one = await approve(pair1);
  must(one.code === 0 && /approved 2 of 2/.test(one.line), one.line);
  const started = await creator('start');
  must(started.ok !== false, `god start: ${started.code ?? started.raw}`);
  await born('Foreman');
  // the stranger's request for this world, made with the same grant, is left unanswered by the run that approved the real one
  const unanswered = async (when) => { const w = await testOwner(stack.base).post('/v1/pair/show', { code: same }); must(w.status === 200 && w.body.code === same, `the stranger's request did not stay unanswered ${when}`); };
  await unanswered('after approval 1');
  step('approval 1: the creator and the Foreman; three wrong requests refused, one of a stranger left unanswered', { runs: 1 });

  // approvals 2 to 5: one builder at a time, each asked only once the one before it is approved and started
  for (const name of SOULS.slice(1)) {
    const words = ['pair', world.url, '--name', name, '--another'];
    if (name === 'Ada') {
      // without --another a home that holds a Soul of this world asks for nothing (souls#6416)
      const { lines, answer } = await node([client, 'pair', world.url, '--name', name], home);
      must(answer.code === 'soul-here' && !lines.some((l) => l.code && l.step === 'approve'), `pair without --another: ${answer.code ?? answer.raw}`);
    }
    const code = await ask(words, home);
    if (name === 'Ada') {
      must((await approve({ Bo: code })).code === 1, 'Ada\'s request was approved as Bo');
      must((await approve({ creator: code })).code === 1, 'Ada\'s request was approved as the creator');
    }
    const r = await approve({ [name]: code });
    must(r.code === 0 && r.line.endsWith(`approved 1 of 1 in the sitting's world: ${name}`), r.line);
    await born(name);
    if (name === 'Ada') {
      // the same request again: the Soul already here answers, nothing is asked, no second birth
      const again = await node([client, ...words], home);
      must(again.answer.step === 'here' && again.answer.soul === seats.Ada.soul && !again.lines.some((l) => l.code && l.step === 'approve'), `Ada asked again: ${JSON.stringify(again.answer).slice(0, 200)}`);
    }
  }
  await unanswered('after approval 5');
  step('approvals 2 to 5: Ada, Bo, Cy and Di, one run each; a request without --another asked nothing; two wrong refused; Ada asked again answered here; the stranger\'s still unanswered', { runs: 4 });

  for (const k of ['soul', 'body']) must(new Set(SOULS.map((n) => seats[n][k])).size === SOULS.length, `two Souls share a ${k}`);
  const held = (await testOwner(stack.base).post('/v1/account/souls')).body.souls.filter((s) => s.world === world.world);
  // the directory's id of a Soul (soul-<id>) and the client's (s_<id>) are the same id
  const bare = (id) => String(id).replace(/^(soul-|s_)/, '');
  must(held.length === SOULS.length && SOULS.every((n) => held.filter((s) => s.name === n && bare(s.soul) === bare(seats[n].soul)).length === 1), `the owner holds ${JSON.stringify(held.map((s) => [s.name, s.soul]))} and the home ${JSON.stringify(seats)}`);
  step('five Souls in one home, by name', { homes: 1, distinctSouls: 5, distinctBodies: 5, ownerHolds: held.length });
  const twice = await approve({ Ada: same });
  must(twice.code === 1 && /already has/.test(twice.line), 'a second Ada was approved');

  // the creator's client is ready once its copy of the world holds the ground
  let ground = false, state = null;
  for (let i = 0; i < 60 && !ground; i++) { if (i) await new Promise((r) => setTimeout(r, 1000)); state = await creator('describe'); ground = (state.nodes ?? []).some((n) => /:ground(@|$)/.test(n.kind)); }
  must(ground, `the creator sees no ground: ${JSON.stringify({ status: await creator('status'), describe: state }).slice(0, 600)}`);
  // the three sites of #6499, each as the runbook places it; the shade's list is the one `site.mjs list` prints
  const site = join(REPO_ROOT, 'tools/playtest/rack-bay/site.mjs'), shadeList = join(dir, 'shade.json');
  writeFileSync(shadeList, execFileSync(process.execPath, [site, 'list', '--plan', 'mars:shade_site'], { encoding: 'utf8' }));
  const sites = [['A', 'mars:deck_single', '4,8.5', join(REPO_ROOT, 'tools/playtest/rack-bay/fixtures/single-bay-east-final-sheet.json')],
    ['B', 'mars:deck_single', '4,48.5', join(REPO_ROOT, 'tools/playtest/rack-bay/fixtures/single-bay-east-final-sheet.json')], ['shade', 'mars:shade_site', '-36,8.5', shadeList]];
  const parts = {};
  for (const [name, plan, at, list] of sites) {
    const placed = await node([site, 'place', '--god', JSON.stringify([process.execPath, client, 'god']), '--list', list, '--plan', plan, '--at', at], god);
    must(placed.answer.ok === true, `site.mjs place ${name}: ${JSON.stringify(placed.answer).slice(0, 300)}`);
    parts[name] = Object.keys(placed.answer.stock).length;
  }
  step('the three sites placed by the creator', parts);

  // the end: every client quits by name, then stage-archive's retirement of the world's Souls
  const quits = [await creator('quit')];
  for (const name of SOULS) quits.push((await node([client, 'quit', '--soul', name], home, 10_000)).answer);
  must(quits.every((q) => q.ok !== false), `a client did not quit: ${JSON.stringify(quits).slice(0, 300)}`);
  const archived = [];
  await endWorld(signedIn, { world: world.world, template: 'genesis', archive: async (_, w) => { archived.push(w); return 'archived'; }, log: (l) => said.push(String(l)) });
  const left = (await testOwner(stack.base).post('/v1/account/souls')).body.souls.filter((s) => s.world === world.world && s.retired !== true);
  must(archived.length === 1 && said.filter((l) => /^retired /.test(l)).length === SOULS.length, `retired ${said.filter((l) => /^retired /.test(l)).length} of ${SOULS.length}`);
  step('the clients quit; the world\'s five Souls retired (the archive itself is the real directory\'s)', { quit: quits.length, retired: SOULS.length, stillListed: left.length });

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
