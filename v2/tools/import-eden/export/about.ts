// K17 (#6068): the old world format's words about its places and things (`about: {title, what, aliases}`) as a
// creator's batch, since the import keeps only each thing's name and cannot write words into a world's text store.
//
// Replays a committed template as `export.ts` does, then writes a `souls-named-batch/1` file of `about` ops
// (`v2/client/src/creator/named.mjs`): each thing's title (field 4), aliases (101) and description (106), as the
// creator's `about` sets them. A creator applies it to a world born from that template, live or local, with
// `souls-god.mjs apply-batch <file>`; a live world is never re-imported. A kind the template defines itself (a `define`
// op: Mars's one-off kinds) carries a description of what its things are; it follows the thing's own description.
//
//   node v2/tools/import-eden/export/about.ts --template <file> --world <name> --out <batch.json>
//   (from the repository root)
//
// A thing is named as the batch names things: by its name, or `<top thing>/<name>` where its name alone names more
// than one thing; one that has no name, or that even so names more than one, is listed under `left_out`. Its import
// name is kept among its aliases, so the batch (and any later one) still finds it once it carries its title. The
// world's own words (its title, description and tour) and a thing's named parts are not a thing's about: they are
// counted under `left_out` for the tasks that carry them (a creator's guide; K15's labelled parts).
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { WorldModel, applyBatch, coreLibrary, correctKitDefines, type Entity } from '../../../../packages/world-compiler/src/index.ts';

const arg = (k: string, d: string) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1]! : d; };
const SEED = arg('--seed', 'eden-local-lifecycle:genesis');
const TEMPLATE = arg('--template', 'worlds/templates/eden-2026.json');
const WORLD = arg('--world', 'eden-2026');
const OUT = arg('--out', '');
/** As `souls-god.mjs` `about` takes them: at most 64 aliases, a description up to 2,000 bytes. */
const ALIASES_MOST = 64, WHAT_MOST = 2000;

const backup = await import('../../import-world/export/backup.ts');
const g = JSON.parse(readFileSync(TEMPLATE, 'utf8'));
const core = backup.coreAssets();
const m = new WorldModel({ constants: { ground: 'land', extent: 1000, ...g.constants }, seed: SEED, assets: (sha: string) => core[sha] });
m.library = coreLibrary();
let tick = 1;
const apply = (batch: unknown, what: string) => { const r = applyBatch(m, batch, 'genesis', tick++, { trusted: true }); if (!r.result.accepted) throw new Error(`${what} refused: ${JSON.stringify(r.result).slice(0, 600)}`); };
if (g.state) apply({ ops: [{ op: 'world', state: g.state }], group: 'genesis' }, 'state');
for (const [i, b] of g.batches.entries()) apply(correctKitDefines({ ops: b.ops, group: b.group ?? 'genesis' }).batch, `batch ${i + 1}`);

const isBody = (e: Entity) => /^core[-/]humanoid@\d+$/.test(e.def);
const things = [...m.entities.values()].filter((e) => !isBody(e));
const top = (e: Entity) => { let t = e; for (let p = m.get(t.in.parent); p; p = m.get(p.in.parent)) t = p; return t; };
const count = (keys: string[]) => keys.reduce((c, k) => c.set(k, (c.get(k) ?? 0) + 1), new Map<string, number>());
const byName = count(things.flatMap((e) => (e.name ? [e.name] : [])));
const byPair = count(things.flatMap((e) => (e.name && top(e) !== e && top(e).name ? [`${top(e).name}/${e.name}`] : [])));
const line = (t: unknown) => (typeof t === 'string' && t.trim() && !/[\r\n]/.test(t) ? t.trim() : null);

const ops: unknown[] = [], left: unknown[] = [];
let parts = 0;
// A kind the template itself defines (its `define` ops: one-off kinds such as Mars's watering can) describes what its
// things are; that description is the thing's too, after its own words about where and what it is.
const defined = new Map<string, string>();
for (const b of g.batches) for (const op of b.ops ?? []) if (op.op === 'define' && typeof op.def?.description === 'string' && op.def.description.trim()) defined.set(op.def.name, op.def.description.trim());
for (const e of things) {
  const a = e.about ?? {}, kindWords = defined.get(String(m.resolvedDef(e.def)?.name ?? ''));
  if (!e.about && !kindWords) continue;
  parts += a.parts?.length ?? 0;
  const t = top(e), pair = e.name && t !== e && t.name ? `${t.name}/${e.name}` : null;
  const node = !e.name ? null : byName.get(e.name) === 1 ? e.name : pair && byPair.get(pair) === 1 ? pair : null;
  if (!node) { left.push({ id: e.id, ...(e.name ? { name: e.name } : {}), why: e.name ? `${byName.get(e.name)} things are named ${e.name}` : 'it has no name' }); continue; }
  const title = line(a.title), own = typeof a.what === 'string' ? a.what.trim() : '';
  const what = [own, kindWords && !own.includes(kindWords) ? kindWords : ''].filter(Boolean).join(' ');
  // Its import name stays among its aliases when the about gives it a title (named.mjs finds it by it after)
  const aliases = title ? [...new Set([...(a.aliases ?? []).map(line).filter((x): x is string => !!x), e.name!])].slice(0, ALIASES_MOST) : [];
  if (Buffer.byteLength(what) > WHAT_MOST) left.push({ node, why: `its description is ${Buffer.byteLength(what)} bytes, more than ${WHAT_MOST}: sent without it` });
  ops.push({ op: 'about', node, ...(title ? { title } : {}), ...(aliases.length ? { aliases } : {}), ...(what && Buffer.byteLength(what) <= WHAT_MOST ? { what } : {}) });
}
if (g.state?.about) left.push({ node: 'the world', why: 'the world\'s own title, description and tour are not a thing\'s about' });
if (parts) left.push({ node: 'named parts', why: `${parts} named parts of things wait for labelled parts (K15)` });

const batch = {
  schema: 'souls-named-batch/1',
  world: WORLD,
  from: TEMPLATE,
  note: `K17 (#6068): the template's words about its places and things, as the creator's about: title (field 4), aliases (101, the import name kept among them) and description (106). Written by v2/tools/import-eden/export/about.ts; apply with souls-god.mjs apply-batch. A field a creator has since given other words is kept.`,
  counts: { about: ops.length, with_title: ops.filter((o) => (o as { title?: string }).title).length, with_what: ops.filter((o) => (o as { what?: string }).what).length },
  ops,
  left_out: left,
};
const text = JSON.stringify(batch, null, 1) + '\n';
if (OUT) { mkdirSync(dirname(OUT), { recursive: true }); writeFileSync(OUT, text); }
console.log(JSON.stringify({ out: OUT || null, ...batch.counts, left_out: left.length }));
if (!OUT) process.stdout.write(text);
