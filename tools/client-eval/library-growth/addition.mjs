#!/usr/bin/env node
// A small addition to a test world's library (#8645): the kinds of `addition.json` defined by the world's creator
// (`souls-god.mjs define`) and one thing of each placed beside the old kind it is like (`apply-batch`). Only the test
// world gets them: nothing is written to content/kinds. `every-act.mjs --add`, `errands.mjs --add` and
// `search/run.mjs --add` each call it before any Soul pairs, so the same runs compare a world with and without them.
//
//   const added = await addTo(god, file, { dir });   // god: rack-bay.mjs `pairCreator`'s; → [{kind, full, name}]
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { join, resolve } from 'node:path';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../../playtest/lib/clock.mjs';

/** Every entry of content/kinds. → Map kind → entry */
export function libraryKinds() {
  const out = new Map();
  for (const f of execFileSync('git', ['ls-files', 'content/kinds'], { cwd: REPO_ROOT, encoding: 'utf8' }).split('\n').filter((f) => f.endsWith('.json'))) {
    const e = JSON.parse(readFileSync(join(REPO_ROOT, f), 'utf8'));
    if (e.format === 'souls-entry/1') out.set(e.kind, e);
  }
  return out;
}

const key = (words) => words.replace(/\W+/g, '_');

/** One added kind's record: its `from` entry with its own name, words and acts (`acts`: old name → new; the rest left
 *  out, with the how-tos that use them). Its look is drawn from the old record's own shape, never its model's name. */
export function recordOf(spec, from) {
  if (!from) throw new Error(`${spec.kind}: no ${spec.from} in content/kinds`);
  const e = structuredClone(from), named = (f) => spec.acts[f];
  for (const a of Object.keys(spec.acts)) if (!e.forms[a]) throw new Error(`${spec.kind}: ${spec.from} has no act ${a}`);
  e.kind = spec.kind;
  e.forms = Object.fromEntries(Object.entries(e.forms).filter(([f]) => named(f)).map(([f, v]) => [named(f), v]));
  for (const f of Object.values(e.forms)) f.effects = (f.effects ?? []).filter((x) => x.change !== 'timer' || named(x.form)).map((x) => (x.change === 'timer' ? { ...x, form: named(x.form) } : x));
  const howtos = Object.entries(e.howtos ?? {}).filter(([, h]) => h.steps.every((s) => named(s.form)));
  e.text = { card: spec.card, ...Object.fromEntries(howtos.map(([, h]) => [h.text, spec.card])), ...Object.fromEntries([spec.category, ...spec.synonyms].map((s) => [key(s), s])) };
  e.card = { text: 'card', category: key(spec.category), synonyms: spec.synonyms.map(key) };
  delete e.howtos;
  if (howtos.length) e.howtos = Object.fromEntries(howtos.map(([n, h]) => [n, { ...h, steps: h.steps.map((s) => ({ ...s, form: named(s.form) })) }]));
  delete e.stock; // a creator's kind has no stock section
  if (e.looks) delete e.looks.model;
  return e;
}

/** Defines the kinds and places the things. A kind or a thing the world does not take stops it with the reason. */
export async function addTo(god, file, { dir, log = () => {}, kinds = libraryKinds() }) {
  const spec = JSON.parse(readFileSync(file, 'utf8')), out = resolve(dir, 'addition');
  mkdirSync(out, { recursive: true });
  for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(500);
  const full = new Map();
  for (const k of spec.kinds) {
    const f = join(out, `${key(k.kind)}.json`);
    writeFileSync(f, JSON.stringify(recordOf(k, kinds.get(k.from)), null, 1));
    const a = await god('define', f);
    if (a.ok !== true || !a.defines) throw new Error(`${k.kind} was not defined: ${JSON.stringify(a).slice(0, 400)}`);
    full.set(k.kind, [a.defines].flat()[0]);
  }
  for (const t of spec.things) {
    const batch = join(out, `${t.name}.json`);
    writeFileSync(batch, JSON.stringify({ schema: 'souls-named-batch/1', world: 'eden-2026', note: spec.note, ops: [{ op: 'place', ...t, kind: full.get(t.kind) }] }, null, 1));
    const placed = await god('apply-batch', batch);
    if (!placed.ok) throw new Error(`${t.name} was not placed: ${JSON.stringify(placed).slice(0, 1000)}`);
  }
  log(`added ${full.size} kinds and ${spec.things.length} things`);
  return spec.kinds.map((k) => ({ kind: k.kind, full: full.get(k.kind), from: k.from }));
}

/** `addTo` as a playtest world's setup: its creator paired, the addition made, the creator's client ended. */
export const adding = (file) => async ({ world, dir, log = () => {}, env = {} }) => {
  const { pairCreator } = await import('../../playtest/rack-bay/rack-bay.mjs');
  const god = await pairCreator({ world, worldDir: world.dir, dir, pkg: env.V2_REPLICA_PKG });
  try { return { added: await addTo(god, file, { dir, log }) }; } finally { await god.quit(); }
};
