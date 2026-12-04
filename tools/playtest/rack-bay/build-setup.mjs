// Creator setup only. No operation from this module runs after build joins.
import {partsBatch, frameBatch, sheetsBatch, ROW} from './first-build.mjs';
import {makePlan, PRESETS} from './make-plan.mjs';
import {v1BuildPlan} from './v1-build-plan.mjs';

// Move only the first frame's pile south: its two posts must clear the second frame's lying approach.
const MOVED = {frame_1: [0, -5.985], frame_2: [2, -5.389], beam_1_low_l: [-3.5, -1.448], beam_1_high_l: [-3.6, -1.448],
  sheet_1_1: [4.3, -3.66], sheet_1_2: [-4.9, .359], sheet_2_1: [-2.3, 4.136], sheet_2_2: [2.3, 4.155]};

export function setupParts(preset, ground) {
  if (preset === 'corridor') throw new Error('V1 corridor staging unproved: native posed-geometry preflight required');
  if (!['single_bay', 'two_bays', 'partial_deck', 'one_wall'].includes(preset)) throw new Error('unsupported joined-build case');
  const plan = preset === 'one_wall' ? makePlan(PRESETS.one_wall) : v1BuildPlan(preset).plan;
  const slots = plan.slots;
  const ops = [...partsBatch(ground).slice(1), ...['frame_1', 'frame_2', 'frame_3'].flatMap((name, i) => frameBatch(ground, name, i === 2 ? 1 : -1)), ...sheetsBatch(ground)];
  const shift = ['two_bays', 'partial_deck'].includes(preset) ? 0 : 1.448;
  const parts = ops.map(op => {
    const place = op.title.replaceAll(' ', '_');
    if (MOVED[place]) op.at = [ROW[0] + MOVED[place][0], 0, ROW[1] + MOVED[place][1]];
    op.at[2] += shift;
    return {place, op};
  }).filter(p => slots[p.place]);
  // The wall panel starts in the outer west pile, clear of the frame lay corridor.
  if (preset === 'one_wall') parts.push({place: 'wall_1_left', op: {op: 'place', name: 1,
    kind: slots.wall_1_left.kinds[0], in: ground, at: [ROW[0] - 5.5, 0, ROW[1] + 2], title: 'wall 1 left'}});
  return parts;
}
