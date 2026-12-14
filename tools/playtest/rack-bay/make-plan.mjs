import { deckRow, groundMarks, write } from '../../entry/plan.mjs';

// Bring the far frame first and fit the high beams before the low pair.
export function makePlan() {
  const {format, kind, owner, slots, ...rest} = deckRow({bays: 1, stair: null, kind: 'mars:deck_single'});
  const {frame_1, frame_2, beam_1_low_l, beam_1_low_r, beam_1_high_l, beam_1_high_r, ...deck} = slots;
  const plan = {format, kind, owner,
    slots: {frame_2, frame_1, beam_1_high_l, beam_1_high_r, beam_1_low_l, beam_1_low_r, ...deck},
    children: {build: {kind: 'mars:carry_activity', most: 1}}, ...rest};
  plan.looks.shape = groundMarks(plan);
  return write(plan);
}
