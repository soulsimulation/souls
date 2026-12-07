#!/usr/bin/env node
// Eden 2026's walkways joined into one network that reaches its named places (#6715, measured by #6524's
// `v2/tools/bench/tests/walkways.rs`). `spec.json` holds the lines, metres, +x east, +z south:
//   moves  a walkway's new line, by its template name: a footpath end or corner that stood in a building, a fountain or
//          a bridge's wet span pulled back onto dry open ground; two quays set 1.5 m back from the canal bridges, so
//          they meet each bridge at its end; the lighthouse breakwater carried on to the island it was short of
//   paths  a new 2 m gravel footpath, from the network out to a named place (`walk-<place>`) or to a walkway that was
//          a part of its own (`walk-join-<walkway>`), laid over dry open ground with a metre and a half to spare
//
// Writes both homes of the same edit (idempotent; re-run after changing spec.json):
//   - worlds/templates/eden-2026.json: one batch, group `eden-6715-walkways`, at the end. Every new Eden, the facts
//     export (`v2/tools/import-eden/export/export.ts`) and the measure read it.
//   - batch.json here: the same footpaths as a `souls-named-batch/1` for a world already born from the template
//     before this batch, applied by its creator with `soul.mjs god apply-batch` (README.md).
//
//   node worlds/patches/eden-2026-walkways-20261207/build.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url)), root = resolve(here, '../../..');
const TPL = `${root}/worlds/templates/eden-2026.json`;
const GROUP = 'eden-6715-walkways';
const spec = JSON.parse(readFileSync(`${here}/spec.json`, 'utf8'));
const tpl = JSON.parse(readFileSync(TPL, 'utf8'));

// The template's own walkway places before this batch: their def and params, so a reshaped one keeps its width.
const placed = new Map();
for (const b of tpl.batches) if (b.group !== GROUP) for (const o of b.ops) if (o.op === 'place' && o.shape?.path) placed.set(o.name, o);
const WIDTH = 2;
const params = { width: WIDTH, material: 'gravel', maxGrade: 0, autoBridge: false, edging: false };

const ops = [];
for (const [name, path] of Object.entries(spec.moves)) {
  if (!placed.has(name)) throw new Error(`no walkway ${name} in the template`);
  ops.push({ op: 'move', id: name, shape: { path } });
}
for (const p of spec.paths) ops.push({ op: 'place', def: 'core/footpath@1', name: p.name, shape: { path: p.line }, params });
const batch = {
  note: `#6715: Eden's walkways joined into one network that reaches its named places: ${Object.keys(spec.moves).length} walkways reshaped onto dry open ground, ${spec.paths.length} footpaths added (worlds/patches/eden-2026-walkways-20261207).`,
  group: GROUP,
  ops,
};
const at = tpl.batches.findIndex((b) => b.group === GROUP);
if (at >= 0) tpl.batches[at] = batch; else tpl.batches.push(batch);
writeFileSync(TPL, JSON.stringify(tpl, null, 2) + '\n');

// The live batch: N1's fields for a thing laid along a line (`soul` src/creator/shapes.mjs): its line (16) and width
// (17) in mm, and the ribbon they make (11), which the page drapes on the ground. A reshaped footpath is removed and
// placed again as `<name>-joined` (a place finds a thing by its name, so the old one would read as already there); the
// lighthouse breakwater's end is the template's only (README.md).
const mm = (pts) => pts.map(([x, z]) => [Math.round(x * 1000), Math.round(z * 1000)]);
function ribbon(line, width) {
  const h = width / 2, left = [], right = [];
  for (let i = 0; i < line.length; i++) {
    const a = line[Math.max(0, i - 1)], b = line[Math.min(line.length - 1, i + 1)];
    const dx = b[0] - a[0], dz = b[1] - a[1], L = Math.hypot(dx, dz) || 1;
    left.push([line[i][0] - (dz / L) * h, line[i][1] + (dx / L) * h]);
    right.push([line[i][0] + (dz / L) * h, line[i][1] - (dx / L) * h]);
  }
  return [...left, ...right.reverse()];
}
const live = (name, line, width) => ({ op: 'place', name, kind: 'eden:footpath', in: 'ground', at: [0, 0, 0], title: null, fields: { 16: mm(line), 17: Math.round(width * 1000), 11: mm(ribbon(line, width)) } });
const liveOps = [];
for (const [name, path] of Object.entries(spec.moves)) {
  const o = placed.get(name);
  if (o.def !== 'core/footpath@1') continue;
  liveOps.push({ op: 'remove', node: name }, live(`${name}-joined`, path, Number(o.params?.width ?? WIDTH)));
}
for (const p of spec.paths) liveOps.push(live(p.name, p.line, WIDTH));
for (const o of liveOps) if (o.title === null) delete o.title;
writeFileSync(`${here}/batch.json`, JSON.stringify({
  schema: 'souls-named-batch/1',
  world: 'eden-2026',
  note: batch.note + ' For a world born before the template had it: the footpaths only; the end of the lighthouse breakwater comes with the template.',
  ops: liveOps,
}, null, 1) + '\n');
console.log(JSON.stringify({ template: { moves: Object.keys(spec.moves).length, places: spec.paths.length }, batch: liveOps.length }));
