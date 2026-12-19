// #8772 a cottage's stair line turns clear of the wall. core-cottage@3 (wall-doorways-all.family.ts) turns off a flight at
// its very end, and where the house is compact that is on the face of the end wall: half the body in the wall. It gets one
// new immutable revision that sets make.args.stairTurn: the line turns that many metres short of the wall. Walls, doors,
// rooms and the stair itself are the revision before's. core-cottage@3 keeps its bytes and its line.
import type { DefInput } from '../../schemas.ts';
import { ALL_DOORS_BUILDINGS, ALL_DOORS_VERSIONS } from './wall-doorways-all.family.ts';

type Def = DefInput & { name: string; version: number; make: { kind: string; gen?: string; args?: Record<string, unknown> }; description?: string };

/** The stair-turn revision of each core building whose line met the wall in Eden: its every-doorway revision plus one. */
export const STAIR_TURN_VERSIONS: Readonly<Record<string, number>> = { 'core-cottage': 4 };
/** Metres the line keeps from a wall it turns before: a standard body's 0.28 m, its 0.06 m clearance and a little over for
 *  the rounding of a turned building. */
export const STAIR_TURN = 0.4;

export const STAIR_TURN_BUILDINGS: DefInput[] = Object.entries(STAIR_TURN_VERSIONS).map(([name, v]) => {
  const d = (ALL_DOORS_BUILDINGS as Def[]).find((x) => x.name === name && x.version === ALL_DOORS_VERSIONS[name]);
  if (!d || ALL_DOORS_VERSIONS[name] !== v - 1) throw new Error(`stair-turn: ${name}@${v - 1} is not its every-doorway revision`);
  const x = structuredClone(d);
  return { ...x, version: v, make: { ...x.make, args: { ...x.make.args, stairTurn: STAIR_TURN } },
    description: `${d.description ?? ''} A Soul on its stair turns off clear of the wall.`.trim() } as DefInput;
});
export default STAIR_TURN_BUILDINGS;
