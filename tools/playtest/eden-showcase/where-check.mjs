#!/usr/bin/env node
// Knows what and where (#6217 A2): a fresh agent with a Soul in Eden, asked where things are, names the right place
// for at least 18 of 20 things sampled across the showcase's areas, graded against the world's own places.
//
//   node tools/playtest/eden-showcase/where-check.mjs up --dir .local/<fresh> [--key <key.json>]
//     a local Eden (fake minds) with Eden's words applied (the about batch, then every names file) and the showcase
//     plans; one Soul paired through the pinned client. It writes the key (20 things, each with the places the world
//     says it is part of), prints the questions and the Soul's command line, and stays up until Ctrl-C or SIGTERM.
//   node tools/playtest/eden-showcase/where-check.mjs grade --key <key.json> --answers <answers.json> [--md <out.md>]
//     answers: {"<thing as asked>": "<the place the agent named>", ...}. An answer is right when it names one of the
//     places the world says the thing is part of (a room, building or named place, by its name or other names).
//
// The agent is given only the questions and the Soul's command line: what the Soul's own copy says (`find`, `look`,
// `inspect`, `map`), never the key.
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { pairCreator } from '../rack-bay/rack-bay.mjs';
import { applyPlan, plansIn, PATCHES } from './showcase.mjs';
import { front, pairSeat } from '../../client-eval/every-act.mjs';
import { sharedRun } from '../lib/served-run.mjs';

export const SAMPLE = 20, PASS = 18;
/** Eden's words in the order they are applied: the template's about batch, the names' first sitting, the rest. */
export const FIRST_NAMES = ['commons-places', 'quarters-places', 'countryside-places', 'shores-places', 'commons-things', 'commons-pond-things', 'east-crossroads-things'];
export function wordFiles(dir = PATCHES) {
  const names = join(dir, 'eden-2026-names-20261206');
  const all = readdirSync(names).filter((f) => f.endsWith('.json')).map((f) => f.replace(/\.json$/, ''));
  const order = [...FIRST_NAMES.filter((f) => all.includes(f)), ...all.filter((f) => !FIRST_NAMES.includes(f)).sort()];
  return [join(dir, 'eden-2026-about-20261205/batch.json'), ...order.map((f) => join(names, `${f}.json`))];
}

/** 20 things the plans place, across their areas in turn: each titled, with a title no other placed thing has. */
export function sample(plans, n = SAMPLE) {
  const count = new Map();
  for (const p of plans) for (const op of p.batch.ops ?? []) if (op.op === 'place' && op.title) count.set(op.title.toLowerCase(), (count.get(op.title.toLowerCase()) ?? 0) + 1);
  const byArea = plans.map((p) => ({ area: p.area, left: (p.batch.ops ?? []).filter((op) => op.op === 'place' && op.title && count.get(op.title.toLowerCase()) === 1) }));
  const out = [];
  for (let round = 0; out.length < n && byArea.some((a) => a.left.length); round++) {
    for (const a of byArea) {
      if (out.length >= n || !a.left.length) continue;
      // spread within an area: its first, then its middle, then its last …
      const k = [0, Math.floor(a.left.length / 2), a.left.length - 1][round % 3] ?? 0;
      const [op] = a.left.splice(Math.min(k, a.left.length - 1), 1);
      out.push({ area: a.area, name: op.name, kind: op.kind, title: op.title });
    }
  }
  return out;
}

const norm = (s) => String(s ?? '').toLowerCase().replace(/[’']/g, '').replace(/[^a-z0-9]+/g, ' ').trim();
/** Right when the answer names one of the thing's places (a whole-word match of its name or another name). */
export function right(answer, places) {
  const a = ` ${norm(answer)} `;
  return places.some((p) => [p.name, ...(p.other ?? [])].some((w) => norm(w).length >= 3 && a.includes(` ${norm(w)} `)));
}

export function grade(key, answers) {
  const ok = accepted(key.things);
  const rows = key.things.map((t, i) => {
    const said = answers[t.title] ?? answers[t.asked] ?? null;
    return { ...t, places: ok[i], said, right: said != null && right(said, ok[i]) };
  });
  const n = rows.filter((r) => r.right).length;
  return { right: n, of: rows.length, pass: n >= PASS, rows };
}

export function gradeMarkdown(g) {
  const esc = (t) => String(t ?? '').replace(/\|/g, '\\|').replace(/\n/g, ' ');
  return [`Right ${g.right} of ${g.of} (needs ${PASS}): ${g.pass ? 'pass' : 'fail'}.`, '', '| area | thing | the world says | the agent said | right |', '|---|---|---|---|---|',
    ...g.rows.map((r) => `| ${r.area} | ${esc(r.title)} | ${esc(r.places.map((p) => p.name).join(' / '))} | ${esc(r.said ?? '(none)')} | ${r.right ? 'yes' : 'no'} |`)].join('\n') + '\n';
}

/** The key: for each sampled thing, every thing the world names by its title (`find <title> --path`, exact names),
 *  and the places it is in, from the world's place path: the innermost two above it that are not things (a room and
 *  its building, a lawn and its field). An answer naming any of them for any such thing is right. */
export async function buildKey(cli, things) {
  for (const t of things) {
    const found = ((await cli('find', t.title, '--path')).found ?? []).filter((r) => norm(r.name) === norm(t.title) && r.path);
    t.asked = t.title;
    t.places = [];
    t.same = found.length;
    // the plan's own thing too, by its name (its alias), when the title finds others first
    const own = ((await cli('find', t.name, '--path')).found ?? []).find((r) => r.kind === t.kind && r.path && (r.why ?? []).some((w) => /^alias: /.test(w)));
    if (own && !found.some((r) => r.id === own.id)) found.push(own);
    for (const r of found) {
      const looked = await cli('inspect', r.id);
      const thingsAbove = new Set((looked.related?.partOf ?? []).filter((p) => p.scale === 'thing').map((p) => p.name));
      const above = r.path.split(' / ').slice(0, -1).filter((n) => !thingsAbove.has(n)).slice(-2);
      above.forEach((name, i) => { if (!t.places.some((p) => p.name === name)) t.places.push({ name, outer: i === 0 && above.length > 1 ? true : above.length === 1, inner: i === 1 ? above[0] : null, path: r.path }); });
    }
  }
  return things;
}

/** The places an answer may name for each thing: the outer one (a building, a field) always; the inner one (a room, a
 *  lawn) when every thing of the key in a place of that name is in the same outer one ("Cafe" yes, "Barn" no). */
export function accepted(things) {
  const outers = new Map();
  for (const t of things) for (const p of t.places) if (p.inner) outers.set(norm(p.name), new Set([...(outers.get(norm(p.name)) ?? []), norm(p.inner)]));
  return things.map((t) => t.places.filter((p) => p.outer || (p.inner && outers.get(norm(p.name))?.size === 1)));
}

async function up(argv, opt) {
  const { startWorld, stopWorld } = await import('../arena/new-engine/world.mjs');
  const { served } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/pin.mjs')).href);
  const dir = resolve(opt('dir')), log = (s) => console.error(`where: ${s}`);
  if (existsSync(join(dir, 'world'))) throw Error('--dir: use a fresh folder');
  const plans = plansIn(PATCHES), things = sample(plans);
  const clientDir = join(dir, 'client');
  await served({ out: clientDir });
  const env = {};
  for (const line of execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/dev/engine-build.mjs'), '--env'], { encoding: 'utf8' }).split('\n')) {
    const m = /^(V2_BIN|V2_REPLICA_PKG)=(.*)$/.exec(line.trim());
    if (m) env[m[1]] = m[2];
  }
  const world = await startWorld({ template: 'worlds/templates/eden-2026.json', dir: join(dir, 'world'), env });
  let god = null, door = null, seat = null;
  const stop = async () => { await seat?.cli('quit').catch(() => null); await god?.quit().catch(() => null); door?.close(); await stopWorld(world); };
  process.on('SIGINT', () => stop().then(() => process.exit(0)));
  process.on('SIGTERM', () => stop().then(() => process.exit(0)));
  try {
    god = await pairCreator({ world, worldDir: world.dir, dir });
    for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(500);
    const applied = [];
    for (const file of [...wordFiles(), ...plans.map((p) => p.file)]) {
      const a = await applyPlan(god, file);
      applied.push({ file: file.slice(PATCHES.length + 1), ok: !!a.ok, counts: a.counts ?? null, code: a.code ?? null });
      log(`${file.slice(PATCHES.length + 1)}: ${a.ok ? 'applied' : `NOT ALL ${a.code ?? ''}`} ${JSON.stringify(a.counts ?? '')}`);
    }
    door = await front(clientDir, world.base);
    seat = await pairSeat({ client: join(clientDir, 'soul.mjs'), site: `${door.url}/w/${world.world}/`, directory: world.directory, dir, name: 'Wren' });
    sharedRun().home(join(seat.folder, '.souls'), () => seat.cli('quit'));  // #8262: its client ends with the process, however it ends
    await buildKey(seat.cli, things);
    const key = { schema: 'souls-where-key/1', applied, things };
    writeFileSync(resolve(opt('key') ?? join(dir, 'key.json')), JSON.stringify(key, null, 1) + '\n');
    console.log(`questions: ${JSON.stringify(things.map((t) => t.asked))}`);
    console.log(`soul: cd ${seat.folder} && SOULS_HOME=${join(seat.folder, '.souls')} BRAIN_MODE=fake node ${join(clientDir, 'soul.mjs')} <words>`);
    console.log('ready');
    await new Promise(() => setInterval(() => {}, 1 << 30));
  } finally { await stop(); }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  if (argv[0] === 'up' && opt('dir')) await up(argv, opt);
  else if (argv[0] === 'key' && opt('dir')) {
    // the key again, from a world `up` left running: its Soul's seat and client under --dir
    const dir = resolve(opt('dir')), folder = join(dir, 'seats', 'wren');
    // client-home: the seat `up` paired and ends; `key` only reads it while `up` runs
    const cli = async (...words) => JSON.parse(execFileSync(process.execPath, [join(dir, 'client', 'soul.mjs'), ...words], { cwd: folder, encoding: 'utf8',
      env: { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' } }).trim().split('\n').pop());
    const file = resolve(opt('key') ?? join(dir, 'key.json')), key = JSON.parse(readFileSync(file, 'utf8'));
    await buildKey(cli, key.things);
    writeFileSync(file, JSON.stringify(key, null, 1) + '\n');
    for (const t of key.things) console.log(`${t.title} (${t.same}): ${t.places.map((p) => p.name).join(' / ')}`);
  }
  else if (argv[0] === 'grade' && opt('key') && opt('answers')) {
    const g = grade(JSON.parse(readFileSync(opt('key'), 'utf8')), JSON.parse(readFileSync(opt('answers'), 'utf8')));
    console.log(JSON.stringify({ right: g.right, of: g.of, pass: g.pass }));
    if (opt('md')) writeFileSync(opt('md'), gradeMarkdown(g));
  } else { console.error('usage: where-check.mjs up --dir .local/<fresh> [--key k.json] | grade --key k.json --answers a.json [--md out.md]'); process.exit(2); }
}
