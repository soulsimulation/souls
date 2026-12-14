import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { inputPath } from './input-path.mjs';

const revisions = new Map([
  ['mars:deck_single', [13, '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f']],
  ['mars:shade_site', [5, '43b55aaebfc99e8dc79407c4f5484a9936ee996a748279f82377b4871fdb877f']],
]);

export function readPlan(kind, bytes = readFileSync(inputPath(kind))) {
  const [count, pin] = revisions.get(kind) ?? [];
  if (createHash('sha256').update(bytes).digest('hex') !== pin) throw new Error(`unexpected revision of ${kind}`);
  const plan = JSON.parse(bytes);
  if (plan.kind !== kind || Object.keys(plan.slots).length !== count) throw new Error(`wrong plan for ${kind}`);
  return plan;
}
