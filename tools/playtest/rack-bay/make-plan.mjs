#!/usr/bin/env node
// Plans remain ordinary entries. Layout comes from the existing row generator;
// this authoring tool selects parts, repeats rows and states the arrival order.
import {deckRow, groundMarks, libraryKinds, write, BAY} from '../../entry/plan.mjs';
import {isMain} from '../../lib/is-main.mjs';

export const PRESETS = Object.freeze({
  two_bays: {kind: 'mars:deck_row_2', baysLong: 2, baysWide: 1, levels: 2, plywood: true, stair: true},
  stack: {kind: 'mars:deck_stack_2', baysLong: 2, baysWide: 2, levels: 2, plywood: true, stair: true},
  corridor: {kind: 'mars:deck_corridor_3', baysLong: 3, baysWide: 1, levels: 2, plywood: false, stair: false},
  single_bay: {kind: 'mars:deck_single', baysLong: 1, baysWide: 1, levels: 2, plywood: true, stair: false},
  one_wall: {kind: 'mars:deck_wall', baysLong: 1, baysWide: 1, levels: 2, plywood: true, stair: false, walls: ['left']},
});

export const V1_PRESETS = Object.freeze({
  single_bay: {...PRESETS.single_bay, beamLevels: ['high', 'low']},
  two_bays: {...PRESETS.two_bays, kind: 'mars:deck_row_2_no_stair', stair: false, beamLevels: ['high', 'low'], completeBays: true},
  corridor: {...PRESETS.corridor, beamLevels: ['high', 'low'], completeBays: true},
  partial_deck: {...PRESETS.two_bays, kind: 'mars:deck_partial_2', stair: false, plywoodBays: [1], beamLevels: ['high', 'low'], completeBays: true},
  one_wall: PRESETS.one_wall,
});

export function makePlan(description, {kinds = libraryKinds()} = {}) {
  const {baysLong = 1, baysWide = 1, levels = 2, deckMm = 1800, plywood = true, plywoodBays, stair = true, walls = [], kind = 'mars:made_plan', beamLevels = ['low', 'high'], completeBays = false} = description;
  if (levels !== 2) throw new Error('unsupported-levels: only the ground and 1.8 m deck are supported');
  if (deckMm !== 1800) throw new Error('unsupported-height: handing parts to higher floors is not supported');
  if (![baysLong, baysWide].every(n => Number.isSafeInteger(n) && n > 0)) throw new Error('invalid-bays');
  if (plywoodBays !== undefined && (!Array.isArray(plywoodBays) ||
      plywoodBays.some(bay => !Number.isSafeInteger(bay) || bay < 1 || bay > baysLong) ||
      new Set(plywoodBays).size !== plywoodBays.length)) throw new Error('invalid-plywood-bays');
  if (plywoodBays !== undefined && plywood !== true) throw new Error('conflicting-plywood-selection');
  const sheetBays = new Set(plywoodBays ?? (plywood ? Array.from({length: baysLong}, (_, i) => i + 1) : []));
  if (walls.some(side => !['left', 'right'].includes(side))) throw new Error('unsupported-wall-side');
  if (!Array.isArray(beamLevels) || beamLevels.length !== 2 ||
      !['low', 'high'].every(level => beamLevels.includes(level)))
    throw new Error('invalid-beam-level-order');
  if (typeof completeBays !== 'boolean') throw new Error('invalid-complete-bays');
  const base = deckRow({bays: baysLong, deckMm, stair: stair ? {bay: 1, side: 'l'} : null, kind, kinds});
  // Explicit authored recipes serialize activity admission beside their slots.
  // Historical descriptions retain their original object layout and bytes.
  const plan = description.beamLevels === undefined ? base : {
    format: base.format, kind: base.kind, owner: base.owner, slots: base.slots,
    children: {build: {kind: 'mars:carry_activity', most: 1}}, ...base,
  };
  const source = plan.slots;
  // Start with the second frame, so the first can lie outwards; each subsequent
  // frame arrives from the opposite end after its predecessor is braced.
  const order = ['frame_2', 'frame_1'];
  for (let bay = 1; bay <= baysLong; bay++) {
    if (bay > 1) order.push(`frame_${bay + 1}`);
    for (const level of beamLevels) for (const side of ['l', 'r']) order.push(`beam_${bay}_${level}_${side}`);
    if (completeBays) {
      order.push(...Object.keys(source).filter(n => n.startsWith(`joist_${bay}_`)));
      if (sheetBays.has(bay)) order.push(...Object.keys(source).filter(n => n.startsWith(`sheet_${bay}_`)));
    }
  }
  if (!completeBays) {
    order.push(...Object.keys(source).filter(n => n.startsWith('joist_')));
    order.push(...Object.keys(source).filter(n => n.startsWith('sheet_') && sheetBays.has(Number(n.split('_')[1]))));
  }
  if (stair) order.push('stair');
  const slots = {};
  // Adjacent sheet edges meet exactly. Each strip keeps its own structural
  // supports; the common deck seam connects them without inventing a joint.
  const width = kinds.get('mars:two_by_four').geometry.bounds_mm[0];
  const rowSpacing = width;
  for (let row = 0; row < baysWide; row++) {
    const prefix = baysWide === 1 ? '' : `row_${row + 1}_`;
    for (const name of order) {
      if (row > 0 && name === 'stair') continue;
      const slot = structuredClone(source[name]);
      slot.at_mm[0] += row * rowSpacing - Math.floor((baysWide - 1) * rowSpacing / 2);
      // Stepped ends leave the adjacent raise footer clear of the first row post.
      slot.at_mm[2] += row * 400;
      if (/^frame_/.test(name) && Number(name.slice(6)) >= 3) slot.approach_mdeg = 180000;
      if (slot.joins) slot.joins = slot.joins.map(j => ({...j, to: prefix + j.to}));
      slots[prefix + name] = slot;
    }
    for (const side of walls) for (let bay = 1; bay <= baysLong; bay++) {
      slots[`${prefix}wall_${bay}_${side}`] = {
        admits: 'thing', kinds: ['mars:plywood_wall'], most: 1,
        at_mm: [row * rowSpacing - Math.floor((baysWide - 1) * rowSpacing / 2) + (side === 'left' ? -BAY.side : BAY.side), 602, (bay - (baysLong + 1) / 2) * BAY.length + row * 400],
        joins: [{to: `${prefix}beam_${bay}_low_${side === 'left' ? 'l' : 'r'}`}],
      };
    }
  }
  plan.slots = slots;
  plan.children = {build: {kind: 'mars:carry_activity', most: 1}};
  if (baysWide > 1) plan.text.card = `${baysLong * baysWide} bays in ${baysWide} touching rows with stepped ends, one 1.8 m deck and an outer stair.`;
  else if (!sheetBays.size) plan.text.card = `${baysLong} bays with an open 2x4 ceiling and no plywood.`;
  else if (sheetBays.size < baysLong) plan.text.card = `${baysLong} bays with plywood on bays ${[...sheetBays].sort((a, b) => a - b).join(', ')}, open joists elsewhere, and ${stair ? 'one stair' : 'no stair'}.`;
  else if (walls.length) plan.text.card = 'One bay with a plywood ceiling and a wall panel on one side.';
  plan.geometry.bounds_mm[0] += (baysWide - 1) * rowSpacing;
  plan.geometry.bounds_mm[2] += (baysWide - 1) * 800;
  plan.looks = {shape: groundMarks(plan, kinds)};
  return plan;
}

if (isMain(import.meta.url)) {
  const description = PRESETS[process.argv[2]] ?? JSON.parse(process.argv[2] ?? '{}');
  process.stdout.write(write(makePlan(description)));
}
