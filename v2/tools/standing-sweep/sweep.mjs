#!/usr/bin/env node
// The standing sweep over our worlds (#8468), one command from the repository root:
//
//   node v2/tools/standing-sweep/sweep.mjs [--out <dir>] [--only <name>,…]
//
// Every template in worlds/templates (a `<name>.json` replayed by the exporter, `v2/tools/import-eden/export`, with
// Eden's map for Eden and Mars's for the Mars campuses, as the showcase and ci.sh export them; a `<name>/facts.json` as committed), and Eden with every showcase
// plan applied in folder order (`worlds/patches/eden-2026-showcase-*/batch.json`, `plans.mjs`), each swept by
// `standing-sweep` (built here with cargo, release): for every standing place and every body class, whether the
// world's standing rule lets a body of the class out of it. Writes each export and sweep, and `report.json` and
// `report.md` (the table for the issue), under --out (default `.local/standing-sweep`). Needs `pnpm install` (the
// exporter reads the content packages). Exits 1 when a world could not be swept, never for what the sweep finds.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../../tools/lib/is-main.mjs';
import { REPO_ROOT } from '../../../tools/lib/paths.mjs';
import { exportFacts, mapFor } from '../../../tools/playtest/arena/new-engine/world.mjs';
import { plansIn } from '../../../tools/playtest/eden-showcase/showcase.mjs';
import { applyPlans } from './plans.mjs';

export const CLASSES = ['small', 'standard', 'medium', 'large', 'giant'];
const TEMPLATES = join(REPO_ROOT, 'worlds/templates');
const KINDS = join(REPO_ROOT, 'content/kinds');
const V2 = join(REPO_ROOT, 'v2');

/** The souls-entry/1 entries under `dir`, by kind: `{hash}` (the text's SHA-256), as a plan's placed kind names one. */
export function entriesIn(dir = KINDS, out = new Map()) {
  for (const f of readdirSync(dir).sort()) {
    const p = join(dir, f);
    if (statSync(p).isDirectory()) { entriesIn(p, out); continue; }
    if (!f.endsWith('.json')) continue;
    const text = readFileSync(p, 'utf8');
    let e;
    try { e = JSON.parse(text); } catch { continue; }
    if (e?.format === 'souls-entry/1' && typeof e.kind === 'string') out.set(e.kind, { hash: createHash('sha256').update(text).digest('hex') });
  }
  return out;
}

/** The worlds swept: `{name, template, facts?}`; a template folder brings its committed facts. */
export function worldsIn(dir = TEMPLATES) {
  return readdirSync(dir).sort().flatMap((f) => {
    const p = join(dir, f);
    // A `genesis/1` file; an upgrade's batch list (`god-batch-list/1`) is no world of its own.
    if (f.endsWith('.json')) return JSON.parse(readFileSync(p, 'utf8')).schema === 'genesis/1' ? [{ name: f.slice(0, -5), template: p }] : [];
    if (statSync(p).isDirectory() && existsSync(join(p, 'facts.json'))) return [{ name: f, template: p, facts: join(p, 'facts.json') }];
    return [];
  });
}

/** The map a world's things name their entries from: Eden's for Eden (`mapFor`), Mars's for the two Mars campuses, as
 *  `v2/tools/ci.sh` exports them; none for the rest, whose things are named by their kinds. */
export function mapOf(w) {
  return mapFor(w.template) ?? (['mars-camp', 'mars-two'].includes(w.name) ? join(REPO_ROOT, 'content/worlds/mars/map.json') : null);
}

/** The places of a sweep no class takes, and those only some take, as table rows. */
export function shortOf(world, sweep) {
  const row = ([place, thing, kind, slot, most, classes, at]) => ({ world, place, thing: thing.replace(/ e_[0-9a-z_]+$/, ''), kind, slot, most, classes, at });
  return { none: sweep.noneTake.map(row), some: sweep.someTake.map(row) };
}

/** How many place and class pairs of a sweep found no floor for the class. */
export const noFloor = (sweep) => CLASSES.reduce((n, c) => n + (sweep.classes[c]?.noFloor ?? 0), 0);

/** The report as Markdown: per world, the counts per class; then every place no class takes, then the rest, grouped. */
export function markdown(results) {
  // A class with no floor at a place is its own column, never a pass: the world judges no rise for it there.
  const lines = ['| World | Standing places | ' + CLASSES.map((c) => `${c} refused`).join(' | ') + ' | No floor (place × class) |', '|---|---:|' + CLASSES.map(() => '---:').join('|') + '|---:|'];
  for (const r of results) {
    if (r.error) { lines.push(`| ${r.name} | not swept: ${r.error.split('\n')[0].slice(0, 120)} |`); continue; }
    lines.push(`| ${r.name} | ${r.sweep.registered} | ` + CLASSES.map((c) => { const k = r.sweep.classes[c]; return k.none + (k.some ? ` (+${k.some} in part)` : ''); }).join(' | ') + ` | ${noFloor(r.sweep)} |`);
  }
  const none = results.flatMap((r) => r.short?.none ?? []), some = results.flatMap((r) => r.short?.some ?? []);
  lines.push('', `### No class can take (${none.length})`, '');
  if (none.length) {
    lines.push('| World | In | Thing | Kind | Slot | At (m, its floor) |', '|---|---|---|---|---|---|');
    for (const p of none) lines.push(`| ${p.world} | ${p.place} | ${p.thing} | ${p.kind} | ${p.slot} | ${p.at.map((v) => (v / 1000).toFixed(2)).join(', ')} |`);
  } else lines.push('None.');
  lines.push('', `### Only some classes can take (${some.length})`, '');
  const groups = new Map();
  for (const p of some) {
    const key = `${p.world}\t${p.kind}\t${p.slot}\t${p.classes.join(',')}`;
    if (!groups.has(key)) groups.set(key, { ...p, n: 0, things: [] });
    const g = groups.get(key);
    g.n++;
    if (g.things.length < 3) g.things.push(`${p.place}/${p.thing}`);
  }
  if (groups.size) {
    lines.push('| World | Kind | Slot | Places | ' + CLASSES.join(' | ') + ' | e.g. |', '|---|---|---|---:|' + CLASSES.map(() => '---').join('|') + '|---|');
    for (const g of groups.values()) lines.push(`| ${g.world} | ${g.kind} | ${g.slot} | ${g.n} | ${g.classes.join(' | ')} | ${g.things.join(', ')}${g.n > 3 ? ', …' : ''} |`);
  } else lines.push('None.');
  return lines.join('\n') + '\n';
}

function main() {
  const arg = (k, d) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
  const out = resolve(arg('--out', join(REPO_ROOT, '.local/standing-sweep')));
  const only = arg('--only', null)?.split(',') ?? null;
  mkdirSync(out, { recursive: true });
  execFileSync('cargo', ['build', '--release', '-p', 'standing-sweep', '--locked'], { cwd: V2, stdio: ['ignore', 'ignore', 'inherit'] });
  const target = process.env.CARGO_TARGET_DIR ? resolve(V2, process.env.CARGO_TARGET_DIR) : join(V2, 'target');
  const bin = join(target, 'release/standing-sweep');
  const entries = entriesIn();
  const worlds = worldsIn();
  const eden = worlds.find((w) => w.name === 'eden-2026');
  if (eden) worlds.push({ name: 'eden-2026+showcase', template: eden.template, plans: plansIn() });
  const results = [];
  for (const w of worlds) {
    if (only && !only.includes(w.name)) continue;
    const r = { name: w.name };
    try {
      let facts = w.facts;
      if (!facts) {
        facts = join(out, `${w.plans ? 'eden-2026' : w.name}.facts.json`);
        if (!w.plans || !existsSync(facts)) exportFacts(w.template, facts, mapOf(w));
      }
      if (w.plans) {
        const applied = applyPlans(JSON.parse(readFileSync(facts, 'utf8')), w.plans.map((p) => ({ name: p.folder, batch: p.batch })), entries);
        r.plans = { plans: w.plans.length, applied: applied.applied, skipped: applied.skipped };
        facts = join(out, `${w.name}.facts.json`);
        writeFileSync(facts, JSON.stringify(applied.facts));
      }
      const text = execFileSync(bin, [facts, '--name', w.name, '--kinds', KINDS], { cwd: V2, maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'pipe'] }).toString();
      writeFileSync(join(out, `${w.name}.sweep.json`), text);
      r.sweep = JSON.parse(text);
      r.short = shortOf(w.name, r.sweep);
      process.stderr.write(`${w.name}: ${r.sweep.registered} standing places, ${r.short.none.length} no class takes, ${r.short.some.length} only some, ${noFloor(r.sweep)} with no floor for a class\n`);
    } catch (e) {
      r.error = String(e.stderr?.toString() || e.message || e).trim();
      process.stderr.write(`${w.name}: not swept: ${r.error.split('\n')[0]}\n`);
    }
    results.push(r);
  }
  const report = results.map(({ sweep, ...r }) => ({ ...r, classes: sweep?.classes, registered: sweep?.registered, declared: sweep?.declared, unplaced: sweep?.unplaced }));
  writeFileSync(join(out, 'report.json'), JSON.stringify(report, null, 1) + '\n');
  const md = markdown(results);
  writeFileSync(join(out, 'report.md'), md);
  process.stdout.write(md);
  if (results.some((r) => r.error)) process.exitCode = 1;
}

if (isMain(import.meta.url)) main();
