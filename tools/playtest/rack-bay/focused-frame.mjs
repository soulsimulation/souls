// A focused fixture derived from the exact owner entry; never a support override.
export function focusedFrame({frame, bay}) {
  if (frame.kind !== 'mars:rack_upright_12ft' || frame.state?.hold_crew?.default !== 1)
    throw Error('focused frame requires the pinned owner one-holder revision');
  const part = structuredClone(frame);
  part.kind = 'rackproof:frame';
  const slot = structuredClone(bay.slots.upright_a);
  slot.kinds = [part.kind];
  const plan = {format: 'souls-entry/1', kind: 'rackproof:frame_plan', owner: 'thing',
    slots: {upright_a: slot}, children: {work: {kind: 'mars:carry_activity', most: 1}}};
  const height = frame.geometry.bounds_mm[1] / 1000;
  const foot = frame.state.member_raise_foot_mm.default / 1000;
  return {frame: part, plan, crew: 2, history: true, commands: ['activity:join'],
    part: {op: 'place', kind: part.kind, at: [4, 0, 8.5 + slot.at_mm[2] / 1000 - foot - height / 2],
      yaw: 90000, title: 'focused frame'}};
}
