// A combined owner turn counts once even when it serves five Souls. Owner messages are outside this budget.
export const OWNER_HOUR = 4, OWNER_DAY = 24;
const minutes = (hhmm) => { const m = /^(\d\d):(\d\d)$/.exec(String(hhmm)); return m ? Number(m[1]) * 60 + Number(m[2]) : null; };
/** #5889: when the owner's quiet hours (this computer's local time) end, if `now` is inside them; else null. */
export function quietUntil(quiet, now) {
  const from = minutes(quiet?.from), to = minutes(quiet?.to);
  if (from === null || to === null || from === to) return null;
  const d = new Date(now), at = d.getHours() * 60 + d.getMinutes();
  if (!(from < to ? at >= from && at < to : at >= from || at < to)) return null;
  const end = new Date(now); end.setHours(Math.floor(to / 60), to % 60, 0, 0);
  if (end.getTime() <= now) end.setDate(end.getDate() + 1);
  return end.getTime();
}
export function ownerBudget(state, now) {
  const delivered = (state.delivered ?? []).filter((t) => now - t < 86_400_000), recent = delivered.filter((t) => now - t < 3_600_000);
  const hour = state.budget?.hour ?? OWNER_HOUR, day = state.budget?.day ?? OWNER_DAY;
  const overHour = recent.length >= hour, overDay = delivered.length >= day;
  // A budget of 0 holds every wake: it is free again an hour or a day on, and then held again.
  const budgetAt = overHour || overDay ? Math.max(overHour ? (recent[recent.length - hour] ?? now) + 3_600_000 : now, overDay ? (delivered[delivered.length - day] ?? now) + 86_400_000 : now) : null;
  const quietAt = quietUntil(state.quiet, now), restAt = Math.max(budgetAt ?? 0, quietAt ?? 0) || null;
  return { hour, day, deliveredLastHour: recent.length, deliveredLast24h: delivered.length, nextAt: restAt,
    restingReason: budgetAt ? 'wake-budget-exhausted' : quietAt ? 'quiet-hours' : null };
}
