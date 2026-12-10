// #6513 (the owner's pick, setting C): wides and aerials take at most WIDE_CAP of Broadcast's shots. Read from the
// rundown (`window.__soulsRundown`, WorldBroadcast.ts), the shots the camera reel scores, so the cap and the score agree.
type Rec = { scale: string | null };
/** At most this share of shots is a wide (W) or an aerial (A), over the last WIDE_WINDOW shots the rundown has scaled. */
export const WIDE_CAP = .35, WIDE_WINDOW = 30;
/** Fewer scaled shots than this are no share yet: the cap holds from the WIDE_LEAST-th shot. */
export const WIDE_LEAST = 4;
/** Whether one more A or W shot would take the share of wides and aerials over WIDE_CAP. */
export function overWide(list: readonly Rec[] = (globalThis as unknown as { __soulsRundown?: Rec[] }).__soulsRundown ?? []): boolean {
  const scaled = list.filter((r) => r.scale).slice(-WIDE_WINDOW);
  if (scaled.length < WIDE_LEAST) return false;
  const wide = scaled.filter((r) => r.scale === 'A' || r.scale === 'W').length;
  return (wide + 1) / (scaled.length + 1) > WIDE_CAP;
}
