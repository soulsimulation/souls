// Two sit on a round carpet and one lies down on it (#7321). core-round-carpet-pack@1 (mesh.json, the frozen corpus)
// keeps its bytes; @2 is the same carpet with the three places its entry (eden:round_carpet) names: a seat each side
// of its middle, 0.8 m out, and a bed just behind the middle, all on its top, 0.05 m up. SEATDEF: a seat's height is
// the model's; the carpet's top is far below a body's standing reach.
import mesh from '../mesh.json' with { type: 'json' };
import type { DefInput } from '../../schemas.ts';

const v1 = mesh.find((d) => d.name === 'core-round-carpet-pack' && d.version === 1)! as unknown as DefInput;
type Slot = NonNullable<DefInput['slots']>[number];
const TOP = 0.05;
const place = (id: string, kind: string, p: [number, number, number]): Slot =>
  ({ id, kind, p, yaw: 0, height: TOP, accepts: { tags: ['body'] }, capacity: 1 }) as Slot;

export const ROUND_CARPET_2: DefInput = {
  ...structuredClone(v1), version: 2,
  description: 'A round woven carpet (rug) for a floor: two can sit on it and one lie down. Licence: CC0 1.0. Source: Quaternius Ultimate House Interior (CC0), via eden-interior.glb.',
  slots: [place('seat-1', 'seat', [-0.8, TOP, 0]), place('seat-2', 'seat', [0.8, TOP, 0]), place('middle', 'bed', [0, TOP, 0.3])],
};

export default [ROUND_CARPET_2];
