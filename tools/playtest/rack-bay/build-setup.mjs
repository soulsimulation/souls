// Creator setup only. No operation from this module runs after build joins.
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {partsBatch, frameBatch, sheetsBatch, ROW} from './first-build.mjs';
import {makePlan, PRESETS} from './make-plan.mjs';
import {v1BuildPlan} from './v1-build-plan.mjs';

// Move only the first frame's pile south: its two posts must clear the second frame's lying approach.
const MOVED = {frame_1: [0, -5.985], frame_2: [2, -5.389], beam_1_low_l: [-3.5, -1.448], beam_1_high_l: [-3.6, -1.448],
  sheet_1_1: [4.3, -3.66], sheet_1_2: [-4.9, .359], sheet_2_1: [-2.3, 4.136], sheet_2_2: [2.3, 4.155]};
// Single-bay preparation used by the native thirteen-place build.
const SINGLE_BAY_MOVED = {...MOVED, beam_1_low_l: [0.3, -1.448], beam_1_high_l: [0.4, -1.448],
  sheet_1_2: [-2.5, -.841]};

// Authored corridor piles, metres from ROW. Four separate frame piles sit west of
// every target lay corridor; beams and joists keep separate outside rows.
const CORRIDOR_FRAMES = {frame_1: [-6, -6.9], frame_2: [-6, -2.3],
  frame_3: [-6, 2.3], frame_4: [-6, 6.9]};
function corridorParts(ground) {
  const {plan} = v1BuildPlan('corridor');
  // Keep the original stock operation order and names independently of arrival order.
  return Object.keys(makePlan(PRESETS.corridor).slots).map((place, i) => {
    const slot = plan.slots[place];
    let at, yaw;
    if (CORRIDOR_FRAMES[place]) {
      at = CORRIDOR_FRAMES[place];
      yaw = 90000;
    } else if (place.startsWith('beam_')) {
      const left = slot.at_mm[0] < 0, low = place.includes('_low_');
      at = [left ? (low ? -3.5 : -3.6) : (low ? 2.4 : 3), slot.at_mm[2] / 1000];
    } else if (place.startsWith('joist_')) {
      at = [4.7, slot.at_mm[2] / 1000];
    } else throw new Error('unsupported corridor stock');
    return {place, op: {op: 'place', name: i + 1, kind: slot.kinds[0], in: ground,
      at: [ROW[0] + at[0], 0, ROW[1] + at[1]], ...(yaw === undefined ? {} : {yaw}),
      title: place.replaceAll('_', ' ')}};
  });
}

export function setupParts(preset, ground) {
  // Candidate creator input only; the full native build has not passed.
  if (preset === 'single_bay_west') {
    const bytes = readFileSync(new URL('./fixtures/single-bay-west.json', import.meta.url));
    if (createHash('sha256').update(bytes).digest('hex') !== 'f713a05ca2c3d8a95fb93636df695f8ad393e19d8b8f33135fee561010229cf5')
      throw new Error('V1 preparation revision mismatch');
    return JSON.parse(bytes).map(part => ({...part, op: {...part.op, in: ground}}));
  }
  // Separate authored final-sheet approach; native single-bay execution remains unproved.
  if (preset === 'single_bay_east_final_sheet') {
    const bytes = readFileSync(new URL('./fixtures/single-bay-east-final-sheet.json', import.meta.url));
    if (createHash('sha256').update(bytes).digest('hex') !== 'e819b101f1643f745b58410aba02897f6fb96dfcf716209a58e871d4430df66e')
      throw new Error('V1 preparation revision mismatch');
    return JSON.parse(bytes).map(part => ({...part, op: {...part.op, in: ground}}));
  }
  // Authored future-beam piles; original corridor staging stays available as its own case.
  // Every future bay keeps all four beams east of the current bay's last right stock (7.0), as the
  // native two-bay preparation does: a crew takes the loose stock nearest its first free member.
  if (preset === 'corridor_composed') {
    const bytes = readFileSync(new URL('./fixtures/corridor-composed.json', import.meta.url));
    if (createHash('sha256').update(bytes).digest('hex') !== '7280e1d493ce49c93dd7547a102be17c1ecc9cb3279c607bed870995ffdbec41')
      throw new Error('V1 preparation revision mismatch');
    return JSON.parse(bytes).map(part => ({...part, op: {...part.op, in: ground}}));
  }
  // Explicit authored recipes share the native composed stock operations.
  if (['two_bays_composed', 'partial_deck_composed'].includes(preset)) {
    const bytes = readFileSync(new URL('./fixtures/two-bays-composed.json', import.meta.url));
    if (createHash('sha256').update(bytes).digest('hex') !== '7486868cea04bb37dde67171482c057af04162a620d210dba3a8c736125a6525')
      throw new Error('V1 preparation revision mismatch');
    const {slots} = v1BuildPlan(preset).plan;
    return JSON.parse(bytes).filter(part => Object.hasOwn(slots, part.place))
      .map(part => ({...part, op: {...part.op, in: ground}}));
  }
  // Existing served shade preparation: standing bents on their targets, rails
  // 500 mm outside theirs, and the cloth below its target. All remain loose.
  if (preset === 'timber_shade') {
    const {plan} = v1BuildPlan(preset);
    return Object.entries(plan.slots).map(([place, slot], i) => {
      const [x, , z] = slot.at_mm;
      const outside = place === 'rail_l' ? -500 : place === 'rail_r' ? 500 : 0;
      return {place, op: {op: 'place', name: i + 1, kind: slot.kinds[0], in: ground,
        at: [ROW[0] + (x + outside) / 1000, 0, ROW[1] + z / 1000], title: place.replaceAll('_', ' ')}};
    });
  }
  if (preset === 'corridor') return corridorParts(ground);
  if (!['single_bay', 'two_bays', 'partial_deck', 'one_wall'].includes(preset)) throw new Error('unsupported joined-build case');
  const plan = preset === 'one_wall' ? makePlan(PRESETS.one_wall) : v1BuildPlan(preset).plan;
  const slots = plan.slots;
  const ops = [...partsBatch(ground).slice(1), ...['frame_1', 'frame_2', 'frame_3'].flatMap((name, i) => frameBatch(ground, name, i === 2 ? 1 : -1)), ...sheetsBatch(ground)];
  const shift = ['two_bays', 'partial_deck'].includes(preset) ? 0 : 1.448;
  const moved = ['single_bay', 'two_bays', 'partial_deck'].includes(preset) ? SINGLE_BAY_MOVED : MOVED;
  const parts = ops.map(op => {
    const place = op.title.replaceAll(' ', '_');
    if (moved[place]) op.at = [ROW[0] + moved[place][0], 0, ROW[1] + moved[place][1]];
    op.at[2] += shift;
    return {place, op};
  }).filter(p => slots[p.place]);
  // The wall panel starts in the outer west pile, clear of the frame lay corridor.
  if (preset === 'one_wall') parts.push({place: 'wall_1_left', op: {op: 'place', name: 1,
    kind: slots.wall_1_left.kinds[0], in: ground, at: [ROW[0] - 5.5, 0, ROW[1] + 2], title: 'wall 1 left'}});
  return parts;
}
