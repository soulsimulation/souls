// #8772 spiral flights with a landing between them. core-tower@3 and core-lighthouse@3 (wall-doorways-all.family.ts) start
// each flight where the last one ends, so a body stepping off a flight walks through the first step of the next. Each gets
// one new immutable revision, pinned in SPIRAL_LANDING_VERSIONS, that sets make.args.stairGap: a flight ends that many
// metres short of the next one's start, and the rail round the floor is open at both. Walls, doors, rooms and where every
// flight starts are the revision before's. Older revisions keep their bytes and are drawn as they were.
import type { DefInput } from '../../schemas.ts';
import { ALL_DOORS_BUILDINGS, ALL_DOORS_VERSIONS } from './wall-doorways-all.family.ts';

type Def = DefInput & { name: string; version: number; make: { kind: string; gen?: string; args?: Record<string, unknown> }; description?: string };

/** The landing revision of each core building with more than one spiral flight: its every-doorway revision plus one. */
export const SPIRAL_LANDING_VERSIONS: Readonly<Record<string, number>> = { 'core-tower': 4, 'core-lighthouse': 4 };
/** Metres between one flight's end and the next one's start: a body's 0.34 m (its radius and clearance), the 0.1 m a step's
 *  solid reaches past its own edge, and room to turn. From 0.6 m no flight of Eden's towers meets the next; at 1 m two bodies
 *  that meet on a landing both arrive. */
export const STAIR_GAP = 1.0;

export const SPIRAL_LANDING_BUILDINGS: DefInput[] = Object.entries(SPIRAL_LANDING_VERSIONS).map(([name, v]) => {
  const d = (ALL_DOORS_BUILDINGS as Def[]).find((x) => x.name === name && x.version === ALL_DOORS_VERSIONS[name]);
  if (!d || ALL_DOORS_VERSIONS[name] !== v - 1) throw new Error(`spiral-landings: ${name}@${v - 1} is not its every-doorway revision`);
  const x = structuredClone(d);
  return { ...x, version: v, make: { ...x.make, args: { ...x.make.args, stairGap: STAIR_GAP } },
    description: `${d.description ?? ''} Each flight of its stair ends a step short of the next, with room to stand between.`.trim() } as DefInput;
});
export default SPIRAL_LANDING_BUILDINGS;
