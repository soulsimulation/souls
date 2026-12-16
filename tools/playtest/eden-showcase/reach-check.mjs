#!/usr/bin/env node
// Can be reached (#8541): the walk points of the things the showcase plans place, and of Eden's own things round them,
// are judged on a local Eden with all the plans applied, by the world's own reach judgment (`worldd::no_reach`), never a
// second copy of it. What that judgment leaves out, this leaves out: a form with no `walk_to` of its own point (a
// picture frame's `nudge`, done from where the body stands) is not judged.
//
//   node tools/playtest/eden-showcase/reach-check.mjs --dir .local/<fresh> [--only <area,…>] [--out <report.json>]
//
// 1. A local Eden starts from its template's facts (fake minds, loopback, everything under --dir): its start judges
//    every walk point of its things (`no-reach.json` beside the entries): the baseline.
// 2. Its creator (test person Ada, rack-bay.mjs `pairCreator`) applies each plan, as showcase.mjs does.
// 3. The world is stopped and started again from its own folder: the start judges every thing again, now with what the
//    plans placed (the judgment is made once, at start; a god's edit is not judged by it).
// 4. Each form listed after and not before is a fault: a placed thing's own (its plan named), or an Eden thing's that
//    a plan's things now shut in (the plans that placed things in the same room named).
//
// It prints one line per fault and a summary, and exits 1 when there is any, 0 when none. Needs the engine's shared
// build (`v2/tools/dev/engine-build.mjs`) and the pinned client. Never a production world or its data.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { exportFacts, startWorld, stopWorld } from '../arena/new-engine/world.mjs';
import { pairCreator } from '../rack-bay/rack-bay.mjs';
import { applyPlan, plansIn, PATCHES, TEMPLATE, MAP } from './showcase.mjs';

/** A no-reach fact's uses keyed by thing and form (`souls-no-reach/1`). → Map "thing form" → use */
export function usesOf(fact) {
  if (fact?.format !== 'souls-no-reach/1') throw Error(`not a souls-no-reach/1 fact: ${fact?.format}`);
  return new Map((fact.uses ?? []).map((u) => [`${u.thing} ${u.form}`, u]));
}

/** The uses listed after the plans and not before. → [use] */
export function newUses(before, after) {
  const was = usesOf(before);
  return [...usesOf(after)].filter(([k]) => !was.has(k)).map(([, u]) => u);
}

/** Each new use named: its thing's name and the plan to blame. `nodes`: the creator's describe ({id, name, parent}),
 *  `plans`: plansIn's. A thing a plan placed is that plan's; a thing of Eden's is blamed on the plans that placed things
 *  in its room (its parent, or a parent's). → [{plans, thing, name, form, point, why}] */
export function blame(uses, nodes, plans) {
  const byId = new Map(nodes.map((n) => [String(n.id), n])), byName = new Map(nodes.filter((n) => n.name).map((n) => [n.name, n]));
  const placedBy = new Map(), inRoom = new Map();
  // a plan's own thing is named by its name or its title (the creator's describe names a thing by its title)
  for (const p of plans) for (const op of p.batch.ops ?? []) {
    if (op.op === 'move' && op.node) { placedBy.set(op.node.split('/').at(-1), p.folder); continue; }
    if (op.op !== 'place' || !op.name) continue;
    for (const n of [op.name, op.title]) if (n && !placedBy.has(n)) placedBy.set(n, p.folder);
    const room = typeof op.in === 'string' ? op.in.split('/')[0] : null;
    if (room) inRoom.set(room, [...new Set([...(inRoom.get(room) ?? []), p.folder])]);
  }
  const up = (n) => { const out = []; for (let k = 0; n && k < 32; k++, n = byId.get(String(n.parent))) out.push(n); return out; };
  return uses.map((u) => {
    const n = byId.get(String(u.thing)), chain = up(n);
    const own = chain.map((c) => placedBy.get(c.name)).find(Boolean);
    const room = own ? [own] : [...new Set(chain.flatMap((c) => inRoom.get(c.name) ?? []))];
    return { plans: room, thing: u.thing, name: n?.name ?? null, form: u.form, point: u.point, why: u.why, placed: !!own && placedBy.has(n?.name) };
  }).sort((a, b) => (a.plans[0] ?? '~').localeCompare(b.plans[0] ?? '~') || String(a.name).localeCompare(String(b.name)) || a.form.localeCompare(b.form));
}

export const line = (f) => `${f.plans.join(', ') || 'no plan in its room'}: ${f.name ?? f.thing} ${f.form} walks to ${f.point}: ${f.why}${f.placed ? '' : ' (an Eden thing the plans shut in)'}`;

const noReach = (worldDir) => JSON.parse(readFileSync(join(worldDir, 'world', 'no-reach.json'), 'utf8'));

async function engineEnv() {
  if (process.env.V2_BIN) return {};
  const env = {};
  for (const l of execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/dev/engine-build.mjs'), '--env'], { encoding: 'utf8' }).split('\n')) {
    const m = /^(V2_BIN|V2_REPLICA_PKG)=(.*)$/.exec(l.trim());
    if (m) env[m[1]] = m[2];
  }
  return env;
}

async function main() {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  if (!opt('dir')) { console.error('usage: reach-check.mjs --dir .local/<fresh> [--only <area,…>] [--out report.json]'); process.exit(2); }
  const dir = resolve(opt('dir')), log = (s) => console.error(`reach-check: ${s}`);
  if (existsSync(join(dir, 'world'))) { console.error('--dir: use a fresh folder'); process.exit(2); }
  mkdirSync(dir, { recursive: true });
  const only = opt('only')?.split(',') ?? null, plans = plansIn(PATCHES).filter((p) => !only || only.includes(p.area)), env = await engineEnv();
  const facts = exportFacts(TEMPLATE, join(dir, 'eden.facts.json'), MAP);
  let world = await startWorld({ facts, dir: join(dir, 'world'), env });
  log(`world up in ${Math.round(world.bootMs / 1000)} s`);
  let before, nodes, applied = [];
  try {
    before = noReach(world.dir);
    const god = await pairCreator({ world, worldDir: world.dir, dir });
    try {
      for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(500);
      for (const p of plans) {
        const a = await applyPlan(god, p.file);
        applied.push({ folder: p.folder, ok: !!a.ok, counts: a.counts ?? null });
        log(`plan ${p.folder}: ${a.ok ? 'applied' : `NOT ALL APPLIED ${a.code ?? ''} ${JSON.stringify(a.each ?? '')} ${JSON.stringify(a.results ?? a.ops ?? a.detail ?? '').slice(0, 2000)}`}`);
      }
      nodes = (await god('describe')).nodes ?? [];
      writeFileSync(join(dir, 'nodes.json'), JSON.stringify(nodes));
    } finally { await god.quit(); }
  } finally { await stopWorld(world); }
  // the start judges the world as it is: started again from its own folder, with what the plans placed
  world = await startWorld({ dir: join(dir, 'world'), env });
  let after;
  try { after = noReach(world.dir); } finally { await stopWorld(world); }
  const faults = blame(newUses(before, after), nodes, plans);
  for (const f of faults) console.log(line(f));
  const report = { schema: 'souls-showcase-reach/1', plans: applied, before: usesOf(before).size, after: usesOf(after).size, faults };
  if (opt('out')) writeFileSync(opt('out'), JSON.stringify(report, null, 2) + '\n');
  console.log(JSON.stringify({ plans: applied.length, notApplied: applied.filter((p) => !p.ok).map((p) => p.folder), before: report.before, after: report.after, faults: faults.length }));
  return faults.length || applied.some((p) => !p.ok) ? 1 : 0;
}

if (isMain(import.meta.url)) main().then((c) => process.exit(c), (e) => { console.error(`reach-check: ${e.stack ?? e.message}`); process.exit(1); });
