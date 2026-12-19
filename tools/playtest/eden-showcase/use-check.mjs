#!/usr/bin/env node
// Can use it (#6217 A3): on a local Eden with the showcase plans applied (fake minds), every kind the plans place is
// found by search and one of its uses succeeds; each that fails is listed with why.
//
//   node tools/playtest/eden-showcase/use-check.mjs --dir .local/<fresh> [--only <area>] [--seats 8] [--kinds a,b]
//     [--out <table.json>] [--md <table.md>]
//
// The world comes up as every-act.mjs's sweep brings one up (the pinned client, the engine's shared build); its
// creator (test person Ada, rack-bay.mjs `pairCreator`) applies each plan, as showcase.mjs does; then the sweep tries
// every act of each placed kind, on the plan's own thing first (`find <its name>`). A kind passes when `find <the
// kind's words>` names a thing of it and one of its acts is done. Fake minds, loopback, everything under --dir.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { pairCreator } from '../rack-bay/rack-bay.mjs';
import { applyPlan, plansIn, PATCHES } from './showcase.mjs';
import { run as sweep, summary as sweepSummary, markdown as sweepMarkdown } from '../../client-eval/every-act.mjs';

/** The kinds the plans place, each with the names of its placed things in plan order. → Map kind → [{name, area}] */
export function placedKinds(plans) {
  const kinds = new Map();
  for (const p of plans) for (const op of p.batch.ops ?? []) {
    if (op.op !== 'place' || !op.kind) continue;
    if (!kinds.has(op.kind)) kinds.set(op.kind, []);
    kinds.get(op.kind).push({ name: op.name, title: op.title ?? null, area: p.area, in: op.in ?? null });
  }
  return kinds;
}

/** The kinds a kind with no act of its own is used through: the kinds of things the plans place in one of its things
 *  (a guestbook's lines, a poll board's options), and the kinds whose entry's forms name it (the rabbit's feed, the
 *  knife's honing stone). `entries`: Map kind → entry. → Map kind → [kind] */
export function usedThrough(placed, entries = new Map()) {
  const out = new Map(), owner = new Map();
  for (const [kind, things] of placed) for (const t of things) owner.set(t.name, kind);
  for (const [kind, things] of placed) for (const t of things) {
    const host = owner.get(t.in);
    if (host && host !== kind) out.set(host, [...new Set([...(out.get(host) ?? []), kind])]);
  }
  for (const [kind, e] of entries) for (const host of placed.keys()) {
    if (host !== kind && placed.has(kind) && JSON.stringify(e?.forms ?? {}).includes(`"${host}"`)) out.set(host, [...new Set([...(out.get(host) ?? []), kind])]);
  }
  return out;
}

/** One verdict per placed kind from the sweep's rows and catalog. A kind with no act of its own passes when a kind it
 *  is used through passes. → [{kind, areas, found, used, verdict, why}] */
export function verdicts(placed, rows, catalog, through = new Map()) {
  const own = verdictsOwn(placed, rows, catalog), by = new Map(own.map((v) => [v.kind, v]));
  return own.map((v) => {
    if (v.verdict !== 'no act') return v;
    const via = (through.get(v.kind) ?? []).map((k) => by.get(k)).find((x) => x?.verdict === 'pass');
    return via ? { ...v, used: true, verdict: 'pass', why: `used through ${via.kind}: ${via.why}` } : { ...v, why: `${v.why}${through.get(v.kind)?.length ? `; used through ${through.get(v.kind).join(', ')}, none passed` : ''}` };
  }).sort((a, b) => (a.verdict === b.verdict ? a.kind.localeCompare(b.kind) : a.verdict === 'fail' ? -1 : b.verdict === 'fail' ? 1 : a.verdict === 'no act' ? -1 : 1));
}

function verdictsOwn(placed, rows, catalog) {
  const listed = new Map((catalog ?? []).map((k) => [k.kind, k]));
  return [...placed].map(([kind, things]) => {
    const areas = [...new Set(things.map((t) => t.area))];
    const mine = rows.filter((r) => r.kind === kind), k = listed.get(kind);
    const base = { kind, areas, placed: things.length };
    if (!k) return { ...base, found: false, used: false, verdict: 'fail', why: 'not in the catalog' };
    const acts = (k.offers ?? []).filter((o) => o !== 'walk');
    if (!acts.length) return { ...base, found: null, used: false, verdict: 'no act', why: 'offers no act (scenery)' };
    const found = mine.length > 0 && !mine.some((r) => (r.notes ?? []).some((n) => /^find ".*" names no /.test(n)));
    const done = mine.find((r) => r.result === 'done');
    const own = done ? !!done.preferred : null;
    const used = !!done;
    const why = used ? `${done.act} done${own ? ' on the plan\'s own' : ''}` : (mine.map((r) => `${r.act}: ${r.code ?? r.why ?? r.result}${r.walk ? ` (walk ${r.walk})` : ''}`).join('; ') || 'not tried');
    return { ...base, found, used, own, verdict: found && used ? 'pass' : 'fail', why };
  }).sort((a, b) => (a.verdict === b.verdict ? a.kind.localeCompare(b.kind) : a.verdict === 'fail' ? -1 : 1));
}

export function verdictMarkdown(list) {
  const n = (v) => list.filter((x) => x.verdict === v).length;
  const esc = (t) => String(t ?? '').replace(/\s*\(?[0-9a-f]{32}-\d+\)?/g, '').replace(/\|/g, '\\|');
  return [`Placed kinds ${list.length}: pass ${n('pass')}, fail ${n('fail')}, offer no act ${n('no act')}.`, '',
    '| kind | areas | found | used | verdict | why |', '|---|---|---|---|---|---|',
    ...list.map((v) => `| ${v.kind} | ${v.areas.join(', ')} | ${v.found === null ? '-' : v.found ? 'yes' : 'no'} | ${v.used ? 'yes' : 'no'} | ${v.verdict} | ${esc(v.why)} |`)].join('\n') + '\n';
}

/** The plans that did not apply, as one reason (`folder: code`, else its ops' counts: `refused 2`), or null when
 *  every one applied. */
export function plansNotApplied(applied) {
  const missed = applied.filter((p) => !p.ok);
  const why = (p) => p.code ?? (p.counts ? Object.entries(p.counts).map(([k, n]) => `${k} ${n}`).join(', ') : 'no answer');
  return missed.length ? `${missed.length} of ${applied.length} plans not applied: ${missed.map((p) => `${p.folder}: ${why(p)}`).join('; ')}` : null;
}

/** The creator applies every plan once the world is up. A sweep asked for with plans stops, with the plans that did
 *  not apply and why, when any did not (#8722): it never goes on as a sweep without them under the same name. `pair`
 *  and `apply` stand in for the creator in tests. → {plans: [{folder, ok, counts}], stop} */
export const applying = (plans, { pair = pairCreator, apply = applyPlan } = {}) => async ({ world, dir, log, env = {} }) => {
  const god = await pair({ world, worldDir: world.dir, dir, pkg: env.V2_REPLICA_PKG });
  for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(500);
  const out = [];
  for (const p of plans) {
    const a = await apply(god, p.file);
    out.push({ folder: p.folder, ok: !!a.ok, counts: a.counts ?? null, tries: a.tries, code: a.code ?? null });
    log(`plan ${p.folder}: ${a.ok ? 'applied' : `NOT ALL APPLIED ${a.code ?? ''}`} ${JSON.stringify(a.counts ?? '')}`);
  }
  const missed = plansNotApplied(out);
  if (missed) {
    await god.quit?.();
    throw Object.assign(new Error(`a sweep with plans stopped: ${missed}`), { plans: out });
  }
  return { plans: out, stop: () => god.quit() };
};

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  if (!opt('dir')) { console.error('usage: use-check.mjs --dir .local/<fresh> [--only <area>] [--seats n] [--kinds a,b] [--out t.json] [--md t.md]'); process.exit(2); }
  const dir = resolve(opt('dir'));
  if (existsSync(join(dir, 'world'))) { console.error('--dir: use a fresh folder'); process.exit(2); }
  const plans = plansIn(PATCHES, opt('only') ?? null), placed = placedKinds(plans), allPlaced = placedKinds(plans);
  const kinds = opt('kinds')?.split(',') ?? [...placed.keys()];
  for (const k of [...placed.keys()]) if (!kinds.includes(k)) placed.delete(k);
  const prefer = new Map([...placed].map(([k, t]) => [k, t.map((x) => x.name)]));
  const t = await sweep({ dir, seats: Number(opt('seats') ?? 8), kinds, setup: applying(plans), prefer, log: (s) => console.error(s) })
    .catch((e) => { console.error(e.message); process.exit(1); });
  const entries = new Map();
  for (const f of execFileSync('git', ['ls-files', 'content/kinds'], { cwd: REPO_ROOT, encoding: 'utf8' }).split('\n').filter((f) => f.endsWith('.json'))) {
    try { const e = JSON.parse(readFileSync(join(REPO_ROOT, f), 'utf8')); if (e.kind) entries.set(e.kind, e); } catch {}
  }
  const list = verdicts(placed, t.rows, t.catalog, usedThrough(allPlaced, entries));
  const s = sweepSummary(t.rows);
  const n = (v) => list.filter((x) => x.verdict === v).length;
  console.log(JSON.stringify({ kinds: list.length, pass: n('pass'), fail: n('fail'), noAct: n('no act'), plans: t.set?.plans?.filter((p) => !p.ok).map((p) => p.folder) ?? [] }));
  if (opt('out')) writeFileSync(opt('out'), JSON.stringify({ schema: 'souls-showcase-use/1', date: new Date().toISOString().slice(0, 10), ran_s: Math.round(t.ms / 1000), plans: t.set?.plans ?? [], kinds: list, sweep: { summary: s, rows: t.rows } }, null, 2) + '\n');
  if (opt('md')) writeFileSync(opt('md'), verdictMarkdown(list) + '\n## Every try\n\n' + sweepMarkdown(t.rows, s));
  process.exit(0);
}
