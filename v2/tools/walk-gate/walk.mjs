#!/usr/bin/env node
// The walk gate on the new engine (#7805): every committed template's world, judged by the engine's own rules (the
// `walk-gate` command, src/lib.rs: the walk map from the world's entry, the places it registers, the classes that take
// each, the walk points no body reaches), compared place by place with baseline/<template>.json. It replaces the old
// engine's walk audit (tools/test-harness/walk, deleted). A place worse on any metric fails, naming it and what is new.
//   node v2/tools/walk-gate/walk.mjs                       every template: export its facts, walk it, compare
//   node v2/tools/walk-gate/walk.mjs --template eden-2026,mars-camp
//   node v2/tools/walk-gate/walk.mjs --write               ... and write the reports as the new baseline
// A baseline changes only in a reviewed change that says in one line why (AGENTS.md, Checks). The facts are the
// repository's own export of each template (v2/tools/import-eden/export/export.ts, with its world's map when a world
// in content/worlds names it); a template folder (worlds/templates/<name>/) carries its facts and its entry. A file of
// god batches (an upgrade, `god-batch-list/1`) is not a template. Run from anywhere; it needs cargo and the workspace's
// packages (pnpm install) for the export.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const HERE = fileURLToPath(new URL('.', import.meta.url));
export const ROOT = resolve(HERE, '../../..');
export const METRICS = ['unreachable', 'oneWay', 'noRoom', 'goalless', 'float', 'unusable'];
/** A float that rose by more than this, m, is worse though the count is not. */
export const FLOAT_RISE_M = 0.3;

/** The committed templates: name, its template file or folder, its world map if a world names it, and its entry (m). */
export function templates(root = ROOT) {
  const dir = join(root, 'worlds/templates'), maps = {};
  for (const w of readdirSync(join(root, 'content/worlds'))) {
    const f = join(root, 'content/worlds', w, 'map.json');
    if (existsSync(f)) maps[JSON.parse(readFileSync(f, 'utf8')).template] = `content/worlds/${w}/map.json`;
  }
  const out = [];
  for (const f of readdirSync(dir).sort()) {
    const p = join(dir, f);
    if (f.endsWith('.json')) {
      if (JSON.parse(readFileSync(p, 'utf8')).schema === 'god-batch-list/1') continue;
      out.push({ name: f.slice(0, -5), template: `worlds/templates/${f}`, map: maps[`worlds/templates/${f}`] ?? null, entry: [0, 0] });
    } else if (existsSync(join(p, 'facts.json'))) {
      const e = existsSync(join(p, 'entry.json')) ? JSON.parse(readFileSync(join(p, 'entry.json'), 'utf8')) : [0, 0];
      out.push({ name: f, facts: `worlds/templates/${f}/facts.json`, entry: e });
    }
  }
  return out;
}

/** The template's facts file: its folder's, else exported into `out`. */
export function factsOf(t, out, root = ROOT) {
  if (t.facts) return join(root, t.facts);
  const f = join(out, `${t.name}.facts.json`);
  execFileSync(process.execPath, ['v2/tools/import-eden/export/export.ts', '--template', t.template, ...(t.map ? ['--map', t.map] : []), '--out', f], { cwd: root, stdio: ['ignore', 'ignore', 'inherit'] });
  return f;
}

/** The walk-gate command, built once (release). */
export function build(root = ROOT) {
  execFileSync('cargo', ['build', '-q', '--release', '-p', 'walk-gate'], { cwd: join(root, 'v2'), stdio: 'inherit' });
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps'], { cwd: join(root, 'v2'), encoding: 'utf8', maxBuffer: 64 << 20 }));
  return join(meta.target_directory, 'release', 'walk-gate');
}

/** One world's report (the command's JSON). */
export function walk(bin, name, facts, entry = [0, 0], root = ROOT) {
  const text = execFileSync(bin, [facts, '--name', name, '--entry', entry.join(','), '--kinds', join(root, 'content/kinds')], { encoding: 'utf8', maxBuffer: 256 << 20 });
  return { text, report: JSON.parse(text) };
}

/** Compare a world's report with its baseline: any place worse on any metric (or a float risen) is a regression. */
export function compare(base, cand) {
  const regressions = [], improved = [];
  const items = (r, m, place) => (r[m] ?? []).filter((i) => i.at(-1) === place).map((i) => i.slice(0, -1).join(' '));
  for (const place of new Set([...Object.keys(base.places), ...Object.keys(cand.places)])) {
    for (const m of METRICS) {
      const was = base.places[place]?.[m] ?? 0, now = cand.places[place]?.[m] ?? 0;
      if (now > was) {
        const old = new Set(items(base, m, place));
        regressions.push({ place, metric: m, was, now, added: items(cand, m, place).filter((i) => !old.has(i)) });
      } else if (now < was) improved.push({ place, metric: m, was, now });
    }
  }
  const before = new Map((base.float ?? []).map(([what, gap]) => [what, Number(gap)]));
  for (const [what, gap, place] of cand.float ?? []) {
    const was = before.get(what);
    if (was !== undefined && Number(gap) > was + FLOAT_RISE_M) regressions.push({ place, metric: 'float-rise', was, now: Number(gap), added: [`${what} +${was} -> +${gap} m`] });
  }
  regressions.sort((a, b) => (a.place < b.place ? -1 : a.place > b.place ? 1 : a.metric < b.metric ? -1 : 1));
  return { ok: regressions.length === 0, regressions, improved, totals: { was: base.totals, now: cand.totals } };
}

/** Plain lines: the totals, each place worse with what is new, and the places better (lower the baseline). */
export function describe(name, c) {
  const lines = [`${name}: ${METRICS.map((m) => `${m} ${c.totals.was[m] ?? 0} -> ${c.totals.now[m] ?? 0}`).join(', ')}`];
  for (const r of c.regressions) lines.push(`  WORSE ${r.place} ${r.metric} ${r.was} -> ${r.now}${r.added.length ? ': ' + r.added.slice(0, 12).join('; ') + (r.added.length > 12 ? `; ... +${r.added.length - 12} more` : '') : ''}`);
  if (c.improved.length) lines.push(`  better in ${c.improved.length} place/metric(s) (lower the baseline: walk.mjs --write): ${c.improved.slice(0, 8).map((i) => `${i.place} ${i.metric} ${i.was}->${i.now}`).join(', ')}`);
  return lines.join('\n');
}

export const baselineFile = (name) => join(HERE, 'baseline', `${name}.json`);
export const readBaseline = (name) => JSON.parse(readFileSync(baselineFile(name), 'utf8'));

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const a = process.argv.slice(2), write = a.includes('--write');
  const only = a.includes('--template') ? a[a.indexOf('--template') + 1].split(',') : null;
  const list = templates().filter((t) => !only || only.includes(t.name));
  if (only && list.length !== only.length) throw Error(`--template: no such template among ${templates().map((t) => t.name).join(', ')}`);
  const out = join(ROOT, '.local/walk-gate'), bin = build();
  mkdirSync(out, { recursive: true });
  let worse = false;
  for (const t of list) {
    const t0 = Date.now(), { text, report } = walk(bin, t.name, factsOf(t, out), t.entry);
    if (write) { mkdirSync(join(HERE, 'baseline'), { recursive: true }); writeFileSync(baselineFile(t.name), text); console.log(`wrote baseline/${t.name}.json: ${JSON.stringify(report.totals)}`); continue; }
    const c = compare(readBaseline(t.name), report);
    worse ||= !c.ok;
    console.log(`${describe(t.name, c)} (${Math.round((Date.now() - t0) / 1000)} s)`);
  }
  console.log(write ? 'baseline written' : worse ? 'WALK WORSE than the baseline' : 'walk: no place worse than the baseline');
  process.exit(worse ? 1 : 0);
}
