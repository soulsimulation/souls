// Project the shade places to the ground with the two rails half a metre farther out.
export function shadeStock(plan) {
  return Object.entries(plan.slots).map(([place, slot], i) => {
    const [x, , z] = slot.at_mm;
    const at = [(4000 + x + Math.sign(x) * 500) / 1000, 0, (8500 + z) / 1000];
    return {place, op: {op: 'place', name: i + 1, kind: slot.kinds[0], in: 'fixture-ground',
      at, title: place.replaceAll('_', ' ')}};
  });
}
