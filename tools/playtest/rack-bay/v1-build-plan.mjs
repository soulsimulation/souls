// Explicit V1 input identities. These are fixture pins, not engine revisions or runtime proof.
import {createHash} from 'node:crypto';
import {existsSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {REPO_ROOT} from '../../lib/paths.mjs';
import {localOutputPath} from './input-path.mjs';

export const V1_BUILD_CASES = Object.freeze({
  single_bay: {entry: 'deck_single', count: 13, sha256: '9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b'},
  two_bays: {entry: 'deck_row_2_no_stair', count: 25, sha256: 'e635511bd7d5eb7c8b9a8fe04153c7e26eabec19470a129b26b3609c9f92a677'},
  corridor: {entry: 'deck_corridor_3', count: 31, sha256: '0f90922312823fc28bbbbc0dc4cba176b115f261ac3a3aaaa7ace98921b28e53'},
  partial_deck: {entry: 'deck_partial_2', count: 23, sha256: 'ba6a995ea8b3e0ce97f9407b48b5c0003371efd677d8dbd6e92e2c6e64bb1fa1'},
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
