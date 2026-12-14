// Staging labels describe the stock to bring. Workers can use any compatible piece.
export function checkCase(plan, list) {
  const missing = new Set(Object.keys(plan.slots));
  for (const {place, op} of list) {
    if (!missing.delete(place)) throw new Error(`unexpected or repeated place ${place}`);
    if (op.op !== 'place' || op.in !== 'fixture-ground' || op.at[1] !== 0 ||
        !plan.slots[place].kinds.includes(op.kind)) throw new Error(`wrong stock for ${place}`);
  }
  if (missing.size) throw new Error(`no stock for ${[...missing].join(', ')}`);
}
