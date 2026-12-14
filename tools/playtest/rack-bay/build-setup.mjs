import { readFileSync } from 'node:fs';
import { checkCase } from './build-case.mjs';
import { shadeStock } from './first-build.mjs';
import { readPlan } from './v1-build-plan.mjs';

const east = new URL('fixtures/single-bay-east-final-sheet.json', import.meta.url);

/** Site-list rows for siteOps or siteScene, in creator order. */
export function setupParts(kind) {
  const plan = readPlan(kind);
  const list = kind === 'mars:shade_site' ? shadeStock(plan) : JSON.parse(readFileSync(east));
  checkCase(plan, list);
  return list;
}
