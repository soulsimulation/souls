// #5628: a gate in the tennis court's fence. core-tennis-court@1 (terrain.json) keeps its bytes: fenced on all four sides
// with no opening, so a Soul put inside one (Eden's world stepped Souls aside into its two courts) could never walk out,
// and the court's play spots were reached by nobody. @2 is the same court with make.args.gate: an opening 1.2 m wide in
// the middle of each short end (pitch/1's fenceRuns), as wide as a door-fitted building's outside doorway, so a body walks
// through it at any angle. Its colliders and its drawn fence are cut the same way; nothing else changes.
import terrain from '../terrain.json' with { type: 'json' };
import type { DefInput } from '../../schemas.ts';

/** The gate's width, m. */
export const COURT_GATE_W = 1.2;

const v1 = terrain.find((d) => d.name === 'core-tennis-court' && d.version === 1) as unknown as DefInput & { make: { kind: 'gen'; gen: string; args?: Record<string, unknown> } };
if (!v1) throw new Error('tennis-court-gate: core-tennis-court@1 is not in terrain.json');

export const TENNIS_COURT_2: DefInput = {
  ...structuredClone(v1), version: 2,
  description: 'A hard tennis court with a net and a high fence, with a gate in the middle of each end.',
  make: { ...v1.make, args: { ...(v1.make.args ?? {}), gate: COURT_GATE_W } },
} as DefInput;

export default [TENNIS_COURT_2];
