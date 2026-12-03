// #5737 D1: parts arrive at their lay poses in plan order; this is not a stockpile layout.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

const entry = name => JSON.parse(readFileSync(new URL(`../../../content/kinds/construction/${name}.json`, import.meta.url)));
const plan = entry('deck_row_2');
const frame = entry('rack_upright_12ft');

// The served two-bay case lays the middle and first frames toward -z, the last toward +z.
// Check the full swept box, conservatively, against each part already seated. Empty future
// places are not obstacles: their loose parts must stay in the staging area until called for.
function blockedRaises(slots) {
  const built = [], blocked = [];
  for (const [name, place] of Object.entries(slots)) {
    const kind = entry(place.kinds[0].split(':')[1]);
    const [x, y, z] = place.at_mm;
    const [width, height, depth] = kind.geometry.bounds_mm;
    if (place.kinds[0] === frame.kind) {
      const dir = z > 0 ? 1 : -1;
      const sweep = [x - width / 2, y, z + Math.min(0, dir * height) - depth / 2,
        x + width / 2, y + height, z + Math.max(0, dir * height) + depth / 2];
      for (const [previous, box] of built) {
        if ([0, 1, 2].every(axis => sweep[axis] < box[axis + 3] && box[axis] < sweep[axis + 3])) {
          blocked.push({ place: name, by: previous });
        }
      }
    }
    built.push([name, [x - width / 2, y, z - depth / 2, x + width / 2, y + height, z + depth / 2]]);
  }
  return blocked;
}

test('two-bay order leaves each arriving frame room to lie at its foot and rise', () => {
  assert.deepEqual(blockedRaises(plan.slots), [], 'an arriving frame crosses an already seated part');
});

test('middle first, then brace the first bay before calling for the last frame', () => {
  assert.deepEqual(Object.keys(plan.slots).slice(0, 11), [
    'frame_2', 'frame_1',
    'beam_1_low_l', 'beam_1_low_r', 'beam_1_high_l', 'beam_1_high_r',
    'frame_3', 'beam_2_low_l', 'beam_2_low_r', 'beam_2_high_l', 'beam_2_high_r',
  ]);
});

test('a first-frame-first regression names the middle frame and its obstacle', () => {
  const { frame_1, frame_2, ...rest } = plan.slots;
  assert.ok(blockedRaises({ frame_1, frame_2, ...rest }).some(r => r.place === 'frame_2' && r.by === 'frame_1'));
});

test('sequential staging does not claim that all frames fit lying at their feet together', () => {
  const spacing = plan.slots.frame_2.at_mm[2] - plan.slots.frame_1.at_mm[2];
  assert.equal(frame.geometry.bounds_mm[1] - spacing, 762);
});
