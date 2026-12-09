#!/usr/bin/env node
// The purpose audit of a world (#7200): every placed thing with the acts its entry offers a Soul, and every entry with
// where the world places it. Reads files only: a template, the named batches applied to it in order, the world's map
// and `content/kinds`. No world is started.
//
//   node tools/worlds/purpose.mjs [--template worlds/templates/eden-2026.json] [--patches <dir|file>,...]
//     [--map content/worlds/eden/map.json] [--kinds content/kinds] [--acts <every-act table.json>]
//     [--out <audit.json>] [--md <audit.md>]
//
// `--patches` defaults to every named batch (`souls-named-batch/1`) under worlds/patches whose `world` is the template's
// group, in folder order. Only `place` and `remove` change what is placed; other ops are counted and left.
//
// A placed thing is bound to an entry by the world's map row for its def (`entry`), else by its kind's own name
// (`core/door@2` → `eden:door`, `eden-sleeping-mat` → `eden:sleeping_mat`), else to none. A batch's `place` names its
// entry (`kind`). The acts a Soul can start are the entry's own forms that start by an act and that some Soul may do
// (`who` is not `world`); the base forms every thing is served (go to, look at, touch) are not counted.
//
// Scenery is a written list beside this command (`scenery.json`): a definition or an entry, its class (structure,
// ground, water, paths, planting) and why. Nothing is scenery because an entry was not written.
//
// Given an every-act table (`tools/client-eval/every-act.mjs`, `souls-every-act/1`), each act is marked by its try:
// done, refused by a stated rule, defect, or not tried.
//
// The two numbers (#7199):
//   purpose   of the placed things that are not scenery, the share whose entry offers an act a Soul can start; with a
//             table, the share with at least one such act seen done or refused by a stated rule
//   coverage  of the entries with an act a Soul can start, the share the world places at least once
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { basename, join, relative, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';

export const SCENERY = join(REPO_ROOT, 'tools/worlds/scenery.json');
const CLASSES = new Set(['structure', 'ground', 'water', 'paths', 'planting']);

const readJson = (f) => JSON.parse(readFileSync(f, 'utf8'));

/** The entry name a def goes by when no map row names one: `core/door@2` → `eden:door`, `eden-sleeping-mat@1` →
 *  `eden:sleeping_mat` (the importer's `kind_name`). */
export function ownEntryName(def) {
  let n = String(def).replace(/@\d+$/, ''), ns = 'eden';
  const slash = n.indexOf('/');
  if (slash > 0) { ns = n.slice(0, slash); n = n.slice(slash + 1); } else if (n.startsWith('core-')) { ns = 'core'; n = n.slice(5); }
  n = n.toLowerCase().replace(/[^a-z0-9_]/g, '_');
  if (ns === 'core') return `eden:${n}`;
  if (ns === 'eden' && n.startsWith('eden_') && n.length > 5) return `eden:${n.slice(5)}`;
  return `${ns.toLowerCase()}:${n}`;
}

/** Every entry under `dir` by its kind: {kind → {file, family, acts: [{act, kind}]}}. */
export function readEntries(dir) {
  const out = new Map();
  const walk = (d) => {
    for (const f of readdirSync(d).sort()) {
      const p = join(d, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (f.endsWith('.json')) {
        const e = readJson(p);
        if (e?.format !== 'souls-entry/1' || !e.kind) continue;
        out.set(e.kind, { file: relative(REPO_ROOT, p), family: basename(d), own: startable(e),
          children: Object.values(e.children ?? {}).map((c) => c?.kind).filter(Boolean) });
      }
    }
  };
  walk(dir);
  // a thing's acts are its own forms and those of the parts it holds as children (a guestbook's lines are signed)
  for (const [kind, e] of out) {
    e.acts = [...e.own.map((act) => ({ act, kind })),
      ...e.children.flatMap((c) => (out.get(c)?.own ?? []).map((act) => ({ act, kind: c })))];
  }
  return out;
}

/** The forms of an entry a Soul can start: started by an act, and someone other than the world may do it. */
export const startable = (entry) => Object.entries(entry.forms ?? {})
  .filter(([, f]) => (f.starts ?? 'act') === 'act' && f.who !== 'world' && f.who !== 'nobody').map(([n]) => n).sort();

/** The named batches under `root` for `world`, in folder order. */
export function batchesFor(world, root = join(REPO_ROOT, 'worlds/patches')) {
  const files = [];
  for (const d of readdirSync(root).sort()) {
    const p = join(root, d);
    for (const f of statSync(p).isDirectory() ? readdirSync(p).sort().map((x) => join(p, x)) : [p]) {
      if (!f.endsWith('.json')) continue;
      let b;
      try { b = readJson(f); } catch { continue; }
      if (b?.schema === 'souls-named-batch/1' && b.world === world) files.push(f);
    }
  }
  return files;
}

/** The placed things of a template with its batches applied in order: [{name, def, entry, root, removed?}] and problems. */
export function placed(tpl, batches, map) {
  const rowOf = new Map((map?.rows ?? []).map((r) => [r.def, r]));
  const things = [], problems = [], byTmp = new Map(), ignored = {};
  // a node path (`int-cafe/cafe-table-1`): the one live thing of that name under those ancestors
  const find = (path) => {
    const segs = String(path).split('/');
    const hits = things.filter((t) => !t.removed && t.name === segs.at(-1) && segs.slice(0, -1).every((s) => chain(t).some((a) => a.name === s)));
    return hits.length === 1 ? hits[0] : null;
  };
  for (const o of (tpl.batches ?? []).flatMap((b) => b.ops ?? [])) {
    if (o.op !== 'place') continue;
    const parent = o.in?.parent;
    const up = parent == null || parent === 'world' ? null : byTmp.get(parent) ?? find(parent);
    if (parent && parent !== 'world' && !up) problems.push(`${o.name}: parent ${parent} not found`);
    const t = { name: o.name, def: o.def, entry: rowOf.get(o.def)?.entry ?? ownEntryName(o.def), parent: up, from: 'template' };
    things.push(t);
    if (o.tmp) byTmp.set(o.tmp, t);
  }
  for (const { file, batch } of batches) {
    for (const o of batch.ops ?? []) {
      if (o.op === 'place') {
        // `in` may end in a room of a thing (`int-cafe/Cafe`): the thing holds it
        const segs = String(o.in ?? '').split('/');
        let up = null;
        for (let n = segs.length; n > 0 && !up && o.in && o.in !== 'ground'; n--) up = find(segs.slice(0, n).join('/'));
        if (o.in && o.in !== 'ground' && !up) problems.push(`${file}: ${o.name} in ${o.in}: not found`);
        things.push({ name: o.name, def: o.kind, entry: o.kind, parent: up, from: file });
      } else if (o.op === 'remove') {
        const t = find(o.node);
        if (t) t.removed = file; else problems.push(`${file}: remove ${o.node}: not found once`);
      } else ignored[o.op] = (ignored[o.op] ?? 0) + 1;
    }
  }
  for (const t of things) t.root = t.parent ? chain(t).at(-1).name : 'ground';
  return { things: things.filter((t) => !t.removed), removed: things.filter((t) => t.removed).length, ignored, problems };
}

/** A thing's ancestors, nearest first. */
function chain(t) {
  const out = [];
  for (let p = t.parent; p; p = p.parent) out.push(p);
  return out;
}

/** The every-act table's tries by entry and act: `kind act` → {result, code, why}. */
export function triesOf(table) {
  const out = new Map();
  for (const r of table?.rows ?? []) {
    const k = `${r.kind} ${r.act}`, prev = out.get(k);
    // one try per act; if a table holds two, a done or a stated refusal outranks a defect
    if (!prev || (prev.result === 'defect' && r.result !== 'defect')) out.set(k, { result: r.result, code: r.code ?? null, why: r.why ?? null });
  }
  return out;
}

/** The scenery list, checked: each line a def or an entry, a known class and a reason. */
export function readScenery(list) {
  const problems = [], byKey = new Map();
  for (const s of list.scenery ?? []) {
    const key = s.entry ?? s.def;
    if (!key) problems.push(`scenery line with neither def nor entry: ${JSON.stringify(s)}`);
    else if (!CLASSES.has(s.class)) problems.push(`${key}: class ${s.class} is not one of ${[...CLASSES].join(', ')}`);
    else if (!s.why) problems.push(`${key}: no reason`);
    else if (byKey.has(key)) problems.push(`${key}: two lines`);
    else byKey.set(key, s);
  }
  return { byKey, problems };
}

const pct = (n, d) => (d ? Math.round((n * 1000) / d) / 10 : null);

/** The audit: both tables, the two numbers, and what could not be read. */
export function audit({ tpl, batches = [], map = null, entries, scenery = { scenery: [] }, acts = null }) {
  const p = placed(tpl, batches, map);
  const sc = readScenery(scenery);
  const tries = acts ? triesOf(acts) : null;
  const sceneryOf = (t) => sc.byKey.get(t.def) ?? sc.byKey.get(t.entry) ?? null;
  const markOf = (entry, act) => (tries ? tries.get(`${entry} ${act}`) ?? { result: 'not-tried' } : null);

  // Table 1: by definition
  const defs = new Map();
  for (const t of p.things) {
    const d = defs.get(t.def) ?? { def: t.def, placed: 0, entry: null, acts: [], scenery: null };
    d.placed++;
    defs.set(t.def, d);
    if (!d.bound) {
      d.bound = true;
      const e = entries.get(t.entry);
      d.entry = e ? t.entry : null;
      d.acts = e ? e.acts.map((a) => ({ ...(a.kind === t.entry ? { act: a.act } : a), ...(tries ? { tried: markOf(a.kind, a.act) } : {}) })) : [];
      const s = sceneryOf(t);
      d.scenery = s ? { class: s.class, why: s.why } : null;
    }
  }
  const byDef = [...defs.values()].map(({ bound, ...d }) => {
    const proven = d.acts.filter((a) => a.tried?.result === 'done' || a.tried?.result === 'refused').length;
    return { ...d, offers: d.acts.length > 0, ...(tries ? { proven: proven > 0 } : {}) };
  }).sort((a, b) => b.placed - a.placed || a.def.localeCompare(b.def));

  // Table 2: by entry
  const where = new Map();
  for (const t of p.things) {
    if (!entries.has(t.entry)) continue;
    const w = where.get(t.entry) ?? new Map();
    w.set(t.root, (w.get(t.root) ?? 0) + 1);
    where.set(t.entry, w);
  }
  const byEntry = [...entries].map(([kind, e]) => {
    const w = where.get(kind) ?? new Map();
    const n = [...w.values()].reduce((a, b) => a + b, 0);
    return { entry: kind, family: e.family, acts: e.acts.length, placed: n,
      where: [...w].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([at, k]) => ({ at, n: k })) };
  }).sort((a, b) => a.entry.localeCompare(b.entry));

  // The two numbers
  const things = byDef.filter((d) => !d.scenery);
  const sum = (xs) => xs.reduce((a, d) => a + d.placed, 0);
  const total = sum(things), offering = sum(things.filter((d) => d.offers));
  const proven = tries ? sum(things.filter((d) => d.proven)) : null;
  const withActs = byEntry.filter((e) => e.acts > 0), placedOnce = withActs.filter((e) => e.placed > 0);
  const scened = byDef.filter((d) => d.scenery);
  const summary = {
    placed: p.things.length, removedByBatches: p.removed, definitions: byDef.length,
    scenery: { placed: sum(scened), definitions: scened.length },
    purpose: { of: total, offer: offering, share: pct(offering, total),
      ...(tries ? { proven, provenShare: pct(proven, total) } : {}),
      none: things.filter((d) => !d.offers).length },
    coverage: { of: withActs.length, placed: placedOnce.length, share: pct(placedOnce.length, withActs.length),
      entries: byEntry.length, entriesPlaced: byEntry.filter((e) => e.placed > 0).length },
  };
  if (tries) {
    // each act of a placed thing that is not scenery, once per entry, by its try
    const seen = new Map();
    for (const d of things) for (const a of d.acts) seen.set(`${a.kind ?? d.entry} ${a.act}`, a.tried.result);
    summary.acts = { of: seen.size };
    for (const v of seen.values()) summary.acts[v] = (summary.acts[v] ?? 0) + 1;
  }
  const unused = [...sc.byKey.keys()].filter((k) => !byDef.some((d) => d.def === k || d.entry === k));
  return { summary, byDef, byEntry, ignoredOps: p.ignored, problems: [...p.problems, ...sc.problems],
    sceneryNotPlaced: unused };
}

const esc = (s) => String(s ?? '').replaceAll('|', '\\|');
const actName = (a) => (a.kind ? `${a.kind.split(':').at(-1)}.${a.act}` : a.act);
const mark = (a) => !a.tried ? actName(a) : `${actName(a)} (${a.tried.result === 'refused' ? `refused: ${a.tried.code}` : a.tried.result === 'defect' ? `defect: ${a.tried.why ?? a.tried.code}` : a.tried.result})`;

/** Both tables and the numbers as Markdown. */
export function markdown(r, { title = 'Purpose audit' } = {}) {
  const s = r.summary;
  const lines = [`# ${title}`, '',
    `- Placed: ${s.placed} things of ${s.definitions} definitions (${s.removedByBatches} removed by batches); scenery ${s.scenery.placed} of ${s.scenery.definitions} definitions.`,
    `- **Purpose:** ${s.purpose.offer} of ${s.purpose.of} placed things that are not scenery offer an act a Soul can start (${s.purpose.share} %)` +
      (s.purpose.proven != null ? `; ${s.purpose.proven} (${s.purpose.provenShare} %) have one seen done or refused by a stated rule.` : '.'),
    ...(s.acts ? [`- Acts of those things, once per entry: ${s.acts.of}; done ${s.acts.done ?? 0}, refused by a stated rule ${s.acts.refused ?? 0}, defect ${s.acts.defect ?? 0}, not tried ${s.acts['not-tried'] ?? 0}.`] : []),
    `- **Coverage:** ${s.coverage.placed} of ${s.coverage.of} entries with an act a Soul can start are placed at least once (${s.coverage.share} %). ${s.coverage.entriesPlaced} of all ${s.coverage.entries} entries are placed.`,
    '', '## By definition', '', '| definition | placed | entry | acts a Soul can start | scenery |', '| --- | ---: | --- | --- | --- |',
    ...r.byDef.map((d) => `| ${esc(d.def)} | ${d.placed} | ${esc(d.entry ?? 'none')} | ${esc(d.acts.map(mark).join(', ') || 'none')} | ${esc(d.scenery ? `${d.scenery.class}: ${d.scenery.why}` : '')} |`),
    '', '## By entry', '', '| entry | acts | placed | where |', '| --- | ---: | ---: | --- |',
    ...r.byEntry.map((e) => `| ${esc(e.entry)} | ${e.acts} | ${e.placed} | ${esc(e.where.slice(0, 4).map((w) => `${w.at} ${w.n}`).join(', ') + (e.where.length > 4 ? `, +${e.where.length - 4} more` : ''))} |`)];
  if (r.problems.length) lines.push('', '## Not read', '', ...r.problems.map((x) => `- ${esc(x)}`));
  return lines.join('\n') + '\n';
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const opt = (k, d = null) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
  const at = (f) => resolve(REPO_ROOT, f);
  const template = opt('template', 'worlds/templates/eden-2026.json');
  const tpl = readJson(at(template));
  const world = tpl.batches?.find((b) => b.group)?.group ?? basename(template, '.json');
  const files = opt('patches') ? opt('patches').split(',').flatMap((x) => statSync(at(x)).isDirectory()
    ? readdirSync(at(x)).sort().filter((f) => f.endsWith('.json')).map((f) => join(at(x), f)) : [at(x)]) : batchesFor(world);
  const batches = files.map((f) => ({ file: relative(REPO_ROOT, f), batch: readJson(f) }))
    .filter((b) => b.batch?.schema === 'souls-named-batch/1');
  const mapFile = opt('map') ?? (existsSync(at(`content/worlds/${world.split('-')[0]}/map.json`)) ? `content/worlds/${world.split('-')[0]}/map.json` : null);
  const map = mapFile ? readJson(at(mapFile)) : null;
  const r = audit({ tpl, batches, map, entries: readEntries(at(opt('kinds', 'content/kinds'))),
    scenery: readJson(at(opt('scenery', SCENERY))), acts: opt('acts') ? readJson(at(opt('acts'))) : null });
  const out = { schema: 'souls-purpose-audit/1', template, map: mapFile, patches: batches.map((b) => b.file), ...r };
  if (opt('out')) writeFileSync(at(opt('out')), JSON.stringify(out, null, 2) + '\n');
  if (opt('md')) writeFileSync(at(opt('md')), markdown(r, { title: `Purpose audit: ${tpl.name ?? world}` }));
  console.log(JSON.stringify({ ...r.summary, problems: r.problems.length, sceneryNotPlaced: r.sceneryNotPlaced }, null, 2));
  if (r.problems.length) for (const x of r.problems.slice(0, 20)) console.error(`not read: ${x}`);
}
