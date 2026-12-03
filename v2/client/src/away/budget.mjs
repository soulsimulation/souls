// A combined owner turn counts once even when it serves five Souls. Owner messages are outside this budget.
export const OWNER_HOUR = 4, OWNER_DAY = 24;
export function ownerBudget(state, now) {
  const delivered = (state.delivered ?? []).filter((t) => now - t < 86_400_000), recent = delivered.filter((t) => now - t < 3_600_000);
  const hour = state.budget?.hour ?? OWNER_HOUR, day = state.budget?.day ?? OWNER_DAY;
  const overHour = recent.length >= hour, overDay = delivered.length >= day;
  const nextAt = overHour || overDay ? Math.max(overHour ? recent[recent.length - hour] + 3_600_000 : now, overDay ? delivered[delivered.length - day] + 86_400_000 : now) : null;
  return { hour, day, deliveredLastHour: recent.length, deliveredLast24h: delivered.length, nextAt, restingReason: nextAt ? 'wake-budget-exhausted' : null };
}
