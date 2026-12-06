// Explicit V1 input identities. These are fixture pins, not engine revisions or runtime proof.
import {createHash} from 'node:crypto';
import {existsSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {REPO_ROOT} from '../../lib/paths.mjs';
import {localOutputPath} from './input-path.mjs';

export const V1_BUILD_CASES = Object.freeze({
  single_bay: {entry: 'deck_single', count: 13, sha256: '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f'},
  two_bays: {entry: 'deck_row_2_no_stair', count: 25, sha256: 'cec783201cb0c456a224fbb80c3ddc13a011b90219366ea63afb44e42feb2deb'},
  corridor_composed: {entry: 'deck_corridor_3', count: 31, sha256: '2d64a3220183f10219b6f45b3f1b791d3d9bdd3209863083466623662879bd95'},
  corridor: {entry: 'deck_corridor_3', count: 31, sha256: '2d64a3220183f10219b6f45b3f1b791d3d9bdd3209863083466623662879bd95'},
  partial_deck: {entry: 'deck_partial_2', count: 23, sha256: '4216d0682954ea58ad036a1bc9add7a325dbf2597f08e7869ce9c87d9e9acb65'},
  timber_shade: {entry: 'timber_shade', count: 5, sha256: '2b3e43f416dece8ba30da92843beee03dc92911715b2b899f349ba559a9d46bd'},
  single_bay_west: {entry: 'deck_single', count: 13, sha256: '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f'},
  single_bay_east_final_sheet: {entry: 'deck_single', count: 13, sha256: '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f'},
  two_bays_composed: {entry: 'deck_row_2_no_stair', count: 25, sha256: 'cec783201cb0c456a224fbb80c3ddc13a011b90219366ea63afb44e42feb2deb'},
  partial_deck_composed: {entry: 'deck_partial_2', count: 23, sha256: '4216d0682954ea58ad036a1bc9add7a325dbf2597f08e7869ce9c87d9e9acb65'},
});
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
export function v1BuildPlan(preset, {root = REPO_ROOT} = {}) {
  const pin = Object.hasOwn(V1_BUILD_CASES, preset) && V1_BUILD_CASES[preset];
  if (!pin) throw Error('unknown V1 build case');
  const file = `content/kinds/construction/${pin.entry}.json`;
  const bytes = readFileSync(join(root, file));
  if (hash(bytes) !== pin.sha256) throw Error('V1 plan entry revision mismatch');
  const plan = JSON.parse(bytes);
  if (plan.kind !== `mars:${pin.entry}` || Object.keys(plan.slots).length !== pin.count)
    throw Error('V1 plan identity mismatch');
  return {plan, bytes, file, pin: {case: preset, kind: plan.kind, count: pin.count, sha256: pin.sha256}};
}

// The ordinary launcher copies its checkout's kinds into this seed directory.
// A same-named different revision must never overwrite the selected plan.
export function seedV1BuildPlan({root = REPO_ROOT, dir, checkout, selection}) {
  const {file, bytes, pin} = selection;
  if (hash(bytes) !== pin.sha256) throw Error('V1 plan bytes changed before seeding');
  const source = join(checkout, file);
  if (existsSync(source) && hash(readFileSync(source)) !== pin.sha256)
    throw Error('pinned checkout has a different V1 plan revision');
  const entries = localOutputPath(root, join(dir, 'world/world/seed/entries/construction'));
  mkdirSync(entries, {recursive: true});
  writeFileSync(join(entries, `${pin.kind.split(':')[1]}.json`), bytes);
  writeFileSync(localOutputPath(root, join(dir, 'plan-pin.json')), JSON.stringify(pin, null, 2));
}
