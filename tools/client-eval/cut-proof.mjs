#!/usr/bin/env node
// A client release candidate, proved as production would serve it, with one command (the client 0.6 cut, #7189). A
// local world of Eden (v2/tools/dev/run.sh, fake minds) serves the candidate as its pinned client (`/v1/config`,
// `eden.mjs` and the rest, the pin written as the cut writes it: the candidate the only release, its floor too). Then:
//
//   A  a fresh home, as the start page says: `eden.mjs` fetched and checked against its published hash, `pair` (New
//      Soul), the owner's approval, `start`; then `look`, `act walk:windmill`, a sit, a walk back read to its end
//      with `--wait`, and an owner's message answered (`next --now`, `ack … --close done`, the message closed on the page)
//   B  an upgrade in place: a home installed and started from the release pinned now (`v2/client/release.json`,
//      0.5.0), then the world serves the candidate and the home runs `upgrade`: its client is the candidate and its
//      Soul answers again, still in the world
//
// Two clients at most, one world, everything on loopback under --dir.
//
//   node tools/client-eval/cut-proof.mjs --dir .local/<fresh> --release <dist>/release.json [--md <table.md>]
//
// <dist> is the candidate built from a soulsimulation/soul checkout (its kit fetched: `node tools/kit.mjs fetch`):
// `node tools/release.mjs build --version 0.6.0 --commit <sha> --out <dist>`. It prints one table, a row per step,
// and exits 1 when any step fails. The table names no address or id; run tools/proof/publication.mjs on it anyway.
import { spawn, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { front } from './every-act.mjs';

const TEMPLATE = 'worlds/templates/eden-2026.json';
const COMMAND_MS = 150_000;
const sha = (b) => createHash('sha256').update(b).digest('hex');
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

/** Every JSON line a command printed (`next` prints one per item). */
function jsonLines(text) {
  return String(text).trim().split('\n').flatMap((line) => { try { return [JSON.parse(line)]; } catch { return []; } });
}

/** A home in its own folder, as the start page makes one: the client fetched there and checked by its hash. */
export async function install(site, folder) {
  mkdirSync(folder, { recursive: true });
  const get = async (name) => { const r = await fetch(new URL(name, site)); if (!r.ok) throw new Error(`${name}: ${r.status}`); return Buffer.from(await r.arrayBuffer()); };
  const client = await get('eden.mjs'), sum = String(await get('eden.mjs.sha256')).trim().split(/\s+/)[0];
  if (sha(client) !== sum) throw new Error('eden.mjs does not match its published hash');
  writeFileSync(join(folder, 'eden.mjs'), client);
  // HOME is the folder too: nothing the client does reaches the machine's own home.
  const env = { PATH: process.env.PATH, HOME: folder, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  const cli = (...words) => new Promise((ok) => {
    const p = spawn(process.execPath, [join(folder, 'eden.mjs'), ...words], { cwd: folder, env, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '';
    const t = setTimeout(() => p.kill('SIGKILL'), COMMAND_MS);
    p.stdout.on('data', (d) => { out += d; });
    p.stderr.on('data', (d) => { err += d; });
    // The last JSON line is the answer; `lines` keeps them all.
    p.on('close', (code) => { clearTimeout(t); const all = jsonLines(out); ok(all.length ? { ...all.at(-1), lines: all } : { ok: false, code, raw: (out + err).slice(-300) }); });
  });
  return { folder, cli };
}

/** New Soul: `pair`, its owner (test person `owner`) approves on the directory, `start`; until it stands in the world. */
async function pair(home, { site, directory, name, owner }) {
  const asked = await home.cli('pair', site, '--name', name);
  if (asked.step !== 'approve') throw new Error(`pair asked no approval: ${JSON.stringify(asked).slice(0, 200)}`);
  const r = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: asked.code, confirm: true, test_person: owner }) });
  if (r.status !== 200) throw new Error(`the owner's approval answered ${r.status}`);
  await home.cli('start');
  return arrived(home);
}

/** The Soul's status once it is connected, synced and has a body (90 s at most). */
async function arrived(home, ms = 90_000) {
  let s = null;
  for (const until = Date.now() + ms; Date.now() < until; await sleep(500)) {
    s = await home.cli('status');
    if (s.connected && !s.syncing && s.body) return s;
  }
  throw new Error(`not in the world after ${ms / 1000} s: ${JSON.stringify(s).slice(0, 200)}`);
}

/** The pin the cut writes (souls#7165's pin-floor): the candidate the only release served, and the floor. */
function candidatePin(rel) {
  const now = JSON.parse(readFileSync(join(REPO_ROOT, 'v2/client/release.json'), 'utf8'));
  return { ...now, version: rel.version, sha256: rel.sha256, bytes: rel.bytes, minVersion: rel.version, supported: [] };
}

export async function run({ dir, release, log = console.log }) {
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const { mailboxSoul } = await import('../playtest/arena/new-engine/director.mjs');
  const { served, readPin } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/pin.mjs')).href);
  dir = resolve(dir);
  mkdirSync(dir, { recursive: true });
  const rel = JSON.parse(readFileSync(release, 'utf8')), before = readPin();
  const sets = { now: join(dir, 'served-now'), candidate: join(dir, 'served-candidate') };
  await served({ out: sets.now });
  await served({ out: sets.candidate, pin: candidatePin(rel), from: join(release, '..', `soul-client-${rel.version}.tar`) });
  const env = {};
  if (!process.env.V2_BIN) {
    for (const line of execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/dev/engine-build.mjs'), '--env'], { encoding: 'utf8' }).split('\n')) {
      const m = /^(V2_BIN|V2_REPLICA_PKG)=(.*)$/.exec(line.trim());
      if (m) env[m[1]] = m[2];
    }
  }
  const rows = [];
  const step = async (part, name, fn) => {
    const t = Date.now();
    let pass = false, note = '';
    try { [pass, note] = await fn(); } catch (e) { note = String(e?.message ?? e).slice(0, 200); }
    rows.push({ part, step: name, pass, s: Math.round((Date.now() - t) / 100) / 10, note: String(note ?? '').replace(/\|/g, '/').slice(0, 160) });
    log(`${part} ${name}: ${pass ? 'pass' : 'FAIL'} ${note}`);
    return pass;
  };
  const world = await startWorld({ template: TEMPLATE, dir: join(dir, 'world'), env });
  log(`world up in ${Math.round(world.bootMs / 1000)} s`);
  let serving = sets.candidate, door = null;
  try {
    door = await front(() => serving, world.base);
    const site = `${door.url}/w/${world.world}/`;

    // A: a fresh home on the candidate.
    let a = null, soulA = null;
    await step('A', 'install from the world, hash checked', async () => {
      a = await install(site, join(dir, 'homes', 'a'));
      const v = (await a.cli('version'));
      return [v.version === rel.version || JSON.stringify(v).includes(rel.version), `client ${v.version ?? JSON.stringify(v).slice(0, 80)}`];
    });
    await step('A', 'New Soul: pair, approve, start', async () => {
      const s = await pair(a, { site, directory: world.directory, name: 'Wren', owner: 'cut-wren' });
      soulA = s.soul;
      return [true, `in the world as ${s.name ?? 'Wren'}`];
    });
    await step('A', 'look', async () => { const l = await a.cli('look'); return [l.ok !== false && !l.code, l.code ?? 'answered']; });
    // An agent says the words; a refusal that names the act to send (`try`) is followed once, as an agent would.
    let windmill = 'walk:windmill';
    await step('A', 'act walk:windmill', async () => {
      const w = await a.cli('act', windmill);
      if (w.ok === true) return [true, `sent${w.resolved ? `, as ${w.resolved.name ?? 'one thing'}` : ''}`];
      const tried = [w.try?.act, ...(w.try?.acts ?? []), ...(Array.isArray(w.try) ? w.try.map((t) => t.act) : [])].find((x) => typeof x === 'string')
        ?? /try (walk:\S+)/.exec(String(w.detail ?? w.message ?? ''))?.[1];
      const found = (await a.cli('find', 'windmill')).found ?? [];
      const seen = `find windmill: ${found.slice(0, 3).map((r) => `${r.name ?? r.kind} ${r.metres ?? '?'} m`).join(', ') || 'nothing'}`;
      if (!tried) return [false, `${w.code}, no act to try; ${seen}`];
      windmill = tried;
      const again = await a.cli('act', windmill);
      return [again.ok === true, `refused ${w.code} (the words are not one thing: ${seen}); its try ${again.ok === true ? 'sent' : again.code}`];
    });
    await step('A', 'sit (act sit:bench --wait)', async () => {
      const s = await a.cli('act', 'sit:bench', '--wait');
      return [s.phase === 'done' || (s.phase === 'running' && !s.stillRunning), `phase ${s.phase ?? s.code ?? '?'}${s.detail ? `: ${String(s.detail).slice(0, 80)}` : ''}`];
    });
    await step('A', 'from the seat, a walk back read to its end (--wait)', async () => {
      const w = await a.cli('act', windmill, '--wait');
      return [w.phase === 'done' && !w.stillRunning, `phase ${w.phase ?? w.code ?? '?'}${w.stillRunning ? ', still running' : ''}${w.detail ? `: ${String(w.detail).slice(0, 80)}` : ''}`];
    });
    await step('A', 'an owner message answered', async () => {
      const post = (path, body) => fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ ...body, test_person: 'cut-wren' }) }).then((r) => r.json());
      const m = await post('/v1/mailbox/put', { soul: mailboxSoul(soulA), text: 'cut proof: are you there?' });
      if (!m?.id) return [false, `mailbox put refused: ${JSON.stringify(m).slice(0, 100)}`];
      let line = null;
      for (const until = Date.now() + 60_000; !line && Date.now() < until; await sleep(500)) {
        const n = await a.cli('next', '--now');
        line = (n.lines ?? []).find((l) => l.kind === 'mail' && l.id === m.id) ?? null;
      }
      if (!line) return [false, 'next --now never handed the message'];
      const ack = await a.cli('ack', m.id, 'here, by the windmill', '--close', 'done');
      let state = null;
      for (const until = Date.now() + 30_000; state !== 'done' && Date.now() < until; await sleep(300)) state = (await post('/v1/mailbox/read', { id: m.id }))?.state;
      return [state === 'done', `handed by next, ack ${ack.ok === false ? ack.code : 'ok'}, on the page: ${state}`];
    });
    // A, the 0.6 behaviours: a table for two, alone (souls#7325, #7326)
    await step('A', 'join where the world lists it, alone at a table for two (#7325, #7326)', async () => {
      const found = (await a.cli('find', 'chess table')).found ?? [];
      if (!found[0]?.id) return [false, 'find chess table: nothing'];
      await a.cli('act', `walk:${found[0].id}`, '--wait');
      const look = await a.cli('look'), listed = JSON.stringify(look.to_join ?? look.toJoin ?? look).includes(found[0].id);
      // `act join:<id>` on a thing with roles is not an act: its refusal's try is the `join` command to_join gives
      // (souls#7325), never another offer (a chess table's `sit`); an agent follows the try
      const j = await a.cli('act', `join:${found[0].id}`, '--wait');
      const command = j.try?.command ?? null;
      if (!command?.startsWith('join ')) return [false, `act join: ${j.code ?? j.phase}, its try ${JSON.stringify(j.try ?? null).slice(0, 80)}`];
      const took = await a.cli(...command.split(' '));
      const lone = /no other Soul is near/.test(JSON.stringify(took));
      const left = await a.cli('leave', found[0].id);
      return [listed && took.ok !== false && lone, `listed in to_join: ${listed}; act join: tries \`${command.replace(/\S+-\d+/, '<id>')}\`; it ${took.ok === false ? `was refused ${took.code}` : 'joined'}; "no other Soul is near" ${lone ? 'said' : 'not said'}; leave ${left.ok === false ? left.code : 'ok'}`];
    });
    // An open-ended ask ("explore the town") as an agent queues it from a seat: a plan of walks, which must get the
    // Soul up and moving, not only report its first step running (souls#7324)
    await step('A', 'from a seat, a queued plan of walks gets moving (#7324)', async () => {
      await a.cli('act', 'sit:bench', '--wait');
      const set = await a.cli('plan', `act ${windmill}`, 'wait 1m', 'act walk:fountain');
      if (set.ok === false) return [false, `plan refused ${set.code}`];
      const seen = [];
      for (const until = Date.now() + 30_000; Date.now() < until; await sleep(2000)) {
        const d = (await a.cli('look')).doing ?? '?';
        if (seen.at(-1) !== d) seen.push(d);
        if (/walk/.test(d)) break;
      }
      const p = await a.cli('plan');
      await a.cli('plan', 'stop');
      return [seen.some((d) => /walk/.test(d)), `doing: ${seen.join(' → ')} in 30 s; plan ${p.plan?.status ?? '?'} step ${p.plan?.step ?? '?'}${p.plan?.last ? `, last ${JSON.stringify(p.plan.last).slice(0, 60)}` : ''}`];
    });
    await a.cli('quit');

    // C: the creator's client, paired with the world's creator grant, and `god free` near the arrival (#6733: < 2 s)
    let c = null;
    await step('C', 'god pair, approved by the creator', async () => {
      c = await install(site, join(dir, 'homes', 'c'));
      const grant = `creator-${readFileSync(join(world.dir, 'creator'), 'utf8').trim()}`, creator = readFileSync(join(world.dir, 'creator-name'), 'utf8').trim();
      const asked = await c.cli('god', 'pair', site, '--creator', grant);
      const code = asked.code ?? /\b([A-Z0-9]{4}-[A-Z0-9]{4}|[0-9]{6})\b/.exec(JSON.stringify(asked))?.[1];
      if (!code) return [false, `god pair asked no approval: ${JSON.stringify(asked).slice(0, 120)}`];
      const r = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ code, confirm: true, test_person: creator }) });
      const started = await c.cli('god', 'pair', site, '--creator', grant, '--wait');
      return [r.status === 200 && started.connected !== false && started.ok !== false, `approval ${r.status}; ${started.step ?? ''} ${started.connected ? 'connected' : JSON.stringify(started).slice(0, 80)}`];
    });
    await step('C', 'god free 8x8 near the arrival, under 2 s (#6733)', async () => {
      const t = Date.now(), f = await c.cli('god', 'free', '8x8', '--near', '0,0'), ms = Date.now() - t;
      return [f.ok !== false && ms < 2000, `${(ms / 1000).toFixed(1)} s; ${f.ok === false ? `${f.code}: ${f.detail ?? ''}` : JSON.stringify(f.free ?? f.at ?? f).slice(0, 80)}`];
    });
    await c?.cli('god', 'quit');

    // B: a home of the release pinned now, upgraded in place.
    serving = sets.now;
    let b = null;
    await step('B', `install ${before.version} and New Soul`, async () => {
      b = await install(site, join(dir, 'homes', 'b'));
      const s = await pair(b, { site, directory: world.directory, name: 'Otto', owner: 'cut-otto' });
      return [true, `client ${before.version}, in the world as ${s.name ?? 'Otto'}`];
    });
    serving = sets.candidate;
    await step('B', `upgrade ${before.version} → ${rel.version} in place`, async () => {
      const u = await b.cli('upgrade');
      const v = await b.cli('version');
      return [JSON.stringify(v).includes(rel.version), `upgrade ${u.ok === false ? `${u.code}: ${u.detail ?? ''}` : 'ok'}; client ${v.version ?? JSON.stringify(v).slice(0, 80)}`];
    });
    await step('B', 'the upgraded Soul answers, still in the world', async () => {
      const s = await arrived(b, 60_000);
      const l = await b.cli('look');
      return [!l.code, `connected, body kept; look ${l.code ?? 'ok'}`];
    });
    await b.cli('quit');
  } finally {
    door?.close();
    await stopWorld(world);
  }
  return { candidate: rel.version, commit: rel.commit ?? null, from: before.version, rows };
}

export function table({ candidate, commit, from, rows }) {
  return [`Client ${candidate}${commit ? ` (soul ${commit.slice(0, 9)})` : ''} on a local Eden world served as production serves it; upgrade from ${from}.`, '',
    '| part | step | result | s | note |', '|---|---|---|---|---|',
    ...rows.map((r) => `| ${r.part} | ${r.step} | ${r.pass ? 'pass' : '**fail**'} | ${r.s} | ${r.note} |`)].join('\n') + '\n';
}

if (isMain(import.meta.url)) {
  const { values } = parseArgs({ options: { dir: { type: 'string' }, release: { type: 'string' }, md: { type: 'string' } } });
  if (!values.dir || !values.release) {
    console.error('usage: node tools/client-eval/cut-proof.mjs --dir .local/<fresh> --release <dist>/release.json [--md <table.md>]');
    process.exit(2);
  }
  const result = await run({ dir: values.dir, release: resolve(values.release) });
  const md = table(result);
  if (values.md) writeFileSync(values.md, md);
  console.log(`\n${md}`);
  process.exit(result.rows.every((r) => r.pass) ? 0 : 1);
}
